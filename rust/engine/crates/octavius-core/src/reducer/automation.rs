use super::helpers::write_keyframe_track;
use crate::commands::SpeedRampSegment;
use crate::keyframes::{add_keyframe, KeyframeTrack};
use crate::model::Project;
use serde_json::Value;

fn empty_track(property: &str) -> KeyframeTrack {
    KeyframeTrack {
        property: property.into(),
        keyframes: Vec::new(),
        default_value: 100.0,
        value_type_name: None,
    }
}

/// Build a clip-local speed curve and neutralize the static rate atomically.
pub fn set_speed_ramp(project: &mut Project, clip_id: &str, mode: &str, mut segments: Vec<SpeedRampSegment>) -> bool {
    let Some(clip) = project.clips.get(clip_id) else { return false; };
    let duration = clip.display.to - clip.display.from;
    let interpolation = match mode { "steps" => "hold", "smooth" => "linear", _ => return false };
    if duration <= 0.0 || segments.is_empty() || segments.iter().any(|s|
        !s.from_ms.is_finite() || !s.to_ms.is_finite() || !s.rate_percent.is_finite()
        || s.from_ms < 0.0 || s.to_ms <= s.from_ms || s.to_ms > duration + 0.5
        || !(1.0..=1000.0).contains(&s.rate_percent)) { return false; }
    segments.sort_by(|a, b| a.from_ms.total_cmp(&b.from_ms));
    let mut track = empty_track("timeRemap");
    if segments[0].from_ms > 0.0 {
        track = add_keyframe(track, 0.0, Value::from(100), interpolation);
    }
    for segment in &segments {
        track = add_keyframe(track, segment.from_ms, Value::from(segment.rate_percent), interpolation);
    }
    let last = segments.last().unwrap();
    let end_rate = if last.to_ms < duration {
        track = add_keyframe(track, last.to_ms, Value::from(100), interpolation);
        100.0
    } else { last.rate_percent };
    track = add_keyframe(track, duration, Value::from(end_rate), interpolation);
    write_keyframe_track(project, clip_id, "timeRemap", &track);
    if let Some(clip) = project.clips.get_mut(clip_id) {
        if let Some(details) = clip.details.as_object_mut() {
            if details.contains_key("playbackRate") { details.insert("playbackRate".into(), Value::from(1)); }
        }
    }
    true
}

/// Generate volume automation from padded speech intervals on the native timeline.
pub fn duck_audio(project: &mut Project, music_id: &str, voice_id: &str, volume: f64, pad: f64, ramp: f64) -> bool {
    if music_id == voice_id || !project.tracks.contains_key(music_id) || !project.tracks.contains_key(voice_id)
        || !volume.is_finite() || !(0.0..=100.0).contains(&volume)
        || !pad.is_finite() || pad < 0.0 || !ramp.is_finite() || ramp < 0.0 { return false; }
    let music: Vec<_> = project.clips.values().filter(|c| c.track_id == music_id)
        .map(|c| (c.id.clone(), c.display.from, c.display.to)).collect();
    let mut speech: Vec<_> = project.clips.values().filter(|c| c.track_id == voice_id)
        .map(|c| ((c.display.from - pad).max(0.0), c.display.to + pad)).collect();
    if music.is_empty() || speech.is_empty() { return false; }
    speech.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (from, to) in speech {
        if let Some(last) = merged.last_mut() {
            if from <= last.1 { last.1 = last.1.max(to); continue; }
        }
        merged.push((from, to));
    }
    for (id, from, to) in music {
        let mut track = empty_track("volume");
        let spans: Vec<_> = merged.iter().filter_map(|&(a, b)| {
            let a = a.max(from); let b = b.min(to);
            (b > a).then_some((a, b))
        }).collect();
        let mut push = |time: f64, value: f64, mode: &str| {
            let previous = std::mem::replace(&mut track, empty_track("volume"));
            track = add_keyframe(previous, (time - from).clamp(0.0, to - from), Value::from(value), mode);
        };
        push(from, 100.0, "hold");
        for (a, b) in spans {
            push((a - ramp).max(from), 100.0, "linear");
            push(a, volume, "linear");
            push(b, volume, "linear");
            push((b + ramp).min(to), 100.0, "linear");
        }
        push(to, 100.0, "hold");
        write_keyframe_track(project, &id, "volume", &track);
    }
    true
}
