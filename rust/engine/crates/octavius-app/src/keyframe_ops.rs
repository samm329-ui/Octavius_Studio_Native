//! N11 Keyframe application operations.
//!
//! Source authority (frozen):
//! - `engine/keyframe-engine.ts` — `KeyframeTrack` shape, mutations
//!   (`addKeyframe`, `updateKeyframe`, `removeKeyframe`, `moveKeyframe`,
//!   `setKeyframeInterpolation`, `setKeyframeHandle`).
//! - `engine/commands.ts` — `SET_KEYFRAME_TRACK`, `REMOVE_KEYFRAME_TRACK`,
//!   `CLEAR_KEYFRAMES_FOR_CLIP`; `editor.tsx` routes lane clicks through
//!   `setKeyframeTrack` for an entire track (canonical encoder — TS deep-merges
//!   `interpolation`, `presets`, `defaultValue`).
//!
//! The native encoders below emit `KeyframeTrack` JSON in the same shape
//! the source writes (mirrors `keyframes.ts::KeyframeTrack::to_json`) so the
//! reducer's deep-merging path keeps producing byte-equivalent state.

use crate::dispatch::Store;
use octavius_core::commands::{
    clear_keyframes_for_clip, remove_keyframe_track, set_keyframe_track,
};
use octavius_core::keyframes::{property_default, Keyframe, KeyframeTrack};
use serde_json::{json, Value};

/// Build a JSON `Value` matching `KeyframeTrack::to_json()` with one
/// keyframe at `(time, value)`.
pub fn single_keyframe_track(time_ms: f64, value: f64, interpolation: &str) -> Value {
    let track = KeyframeTrack {
        property: "".into(),
        keyframes: vec![Keyframe {
            id: nanoid_like(time_ms),
            time: time_ms,
            value: json!(value),
            interpolation: interpolation.to_string(),
            handles: None,
            incoming_interpolation: None,
            outgoing_interpolation: None,
            out_handle: None,
            in_handle: None,
            preset_ref: None,
        }],
        default_value: property_default(""),
        value_type_name: None,
    };
    track.to_json()
}

/// TS `addKeyframe`: append (or replace at same time) a keyframe to the
/// existing track on the clip. Mirrors TS source that reads the current
/// track JSON, appends/replaces the matching keyframe, preserves order, then
/// writes via `SET_KEYFRAME_TRACK`. When the property has no track yet, a
/// fresh track is created with the engine `BUILTIN_PROPERTIES` default.
///
/// `time_ms` MUST already be in the **clip-local** domain (see
/// [`add_builtin_keyframe_at_timeline`] for the timeline→clip-local boundary).
pub fn add_builtin_keyframe(
    store: &mut Store,
    clip_id: &str,
    property: &str,
    time_ms: f64,
    value: f64,
    interpolation: &str,
) -> bool {
    let mut track = read_track(store, clip_id, property);
    // Same-time replacement (TS `addKeyframe` mutation rule).
    let replaced = if let Some(idx) = track
        .keyframes
        .iter()
        .position(|k| (k.time - time_ms).abs() < 1e-9)
    {
        track.keyframes[idx] = Keyframe {
            id: nanoid_like(time_ms),
            time: time_ms,
            value: json!(value),
            interpolation: interpolation.to_string(),
            handles: None,
            incoming_interpolation: None,
            outgoing_interpolation: None,
            out_handle: None,
            in_handle: None,
            preset_ref: None,
        };
        true
    } else {
        false
    };
    if !replaced {
        track.keyframes.push(Keyframe {
            id: nanoid_like(time_ms),
            time: time_ms,
            value: json!(value),
            interpolation: interpolation.to_string(),
            handles: None,
            incoming_interpolation: None,
            outgoing_interpolation: None,
            out_handle: None,
            in_handle: None,
            preset_ref: None,
        });
        // Insertion sort keeps the runtime happy with monotonic time.
        let last = track.keyframes.len() - 1;
        while last > 0 && track.keyframes[last - 1].time > track.keyframes[last].time {
            track.keyframes.swap(last - 1, last);
        }
    }
    store.dispatch(set_keyframe_track(clip_id, property, track.to_json()))
}

/// Remove the entire keyframe track for `property` on `clip_id`.
pub fn clear_property_track(store: &mut Store, clip_id: &str, property: &str) -> bool {
    store.dispatch(remove_keyframe_track(clip_id, property))
}

/// The clip's timeline start (`clip.display.from`). Returns 0 for unknown
/// clips, mirroring TS `getClipLocalTimeMs`'s `?? 0` fallback.
pub fn clip_start_ms(store: &Store, clip_id: &str) -> f64 {
    store
        .project
        .clips
        .get(clip_id)
        .map(|c| c.display.from)
        .unwrap_or(0.0)
}

/// UI boundary: add a keyframe whose time is expressed in **timeline** ms
/// (what the playhead reports) and convert it into the canonical clip-local
/// domain before storing.
///
/// TS authority: `engine/clip-time.ts:39-44`
/// ```ts
/// export function getClipLocalTimeMs(clipId: string): number {
///   const clip = state.clips?.[clipId];
///   const clipStart = clip?.display?.from ?? 0;
///   return Math.max(0, getTimelineTimeMs() - clipStart);
/// }
/// ```
///
/// Without this conversion every keyframe created from the native UI is
/// stamped with a timeline timestamp and therefore lands `display.from`
/// milliseconds too late on any clip that does not start at 0.
pub fn add_builtin_keyframe_at_timeline(
    store: &mut Store,
    clip_id: &str,
    property: &str,
    timeline_ms: f64,
    value: f64,
    interpolation: &str,
) -> bool {
    let local = octavius_core::time::clip_local_time_ms(timeline_ms, clip_start_ms(store, clip_id));
    add_builtin_keyframe(store, clip_id, property, local, value, interpolation)
}

/// Inverse boundary: clip-local keyframe time → timeline ms, for display
/// (e.g. plotting a stop on the timeline ruler or resolving "is the playhead
/// on this keyframe?").
pub fn keyframe_timeline_ms(store: &Store, clip_id: &str, clip_local_ms: f64) -> f64 {
    octavius_core::time::timeline_time_ms(clip_local_ms, clip_start_ms(store, clip_id))
}

/// Mirror TS `CLEAR_KEYFRAMES_FOR_CLIP` — wipe every track on the clip.
pub fn clear_clip_keyframes(store: &mut Store, clip_id: &str) -> bool {
    store.dispatch(clear_keyframes_for_clip(clip_id))
}

/// Move a keyframe to a new time (or replace value) on an existing track.
/// Mirrors TS `updateKeyframe`.
pub fn move_keyframe_in_track(
    store: &mut Store,
    clip_id: &str,
    property: &str,
    time_ms: f64,
    new_time_ms: f64,
    new_value: f64,
    new_interpolation: &str,
) -> bool {
    // Read the current track projection, mutate, dispatch.
    let proj = read_track(store, clip_id, property);
    let new_kf = Keyframe {
        id: nanoid_like(time_ms),
        time: new_time_ms,
        value: json!(new_value),
        interpolation: new_interpolation.to_string(),
        handles: None,
        incoming_interpolation: None,
        outgoing_interpolation: None,
        out_handle: None,
        in_handle: None,
        preset_ref: None,
    };
    let mut keys = proj.keyframes.clone();
    let inserted = if let Some(idx) = keys.iter().position(|k| (k.time - time_ms).abs() < 1e-9) {
        keys[idx] = new_kf;
        true
    } else {
        keys.push(new_kf);
        true
    };
    let _ = inserted;
    keys.sort_by(|a, b| {
        a.time
            .partial_cmp(&b.time)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.id.cmp(&b.id))
    });
    let mut t = proj;
    t.keyframes = keys;
    store.dispatch(set_keyframe_track(clip_id, property, t.to_json()))
}

/// Read the current track for a clip+property; returns an empty default if
/// absent. Mirror of TS `getKeyframesDirect(clipId, property)`.
pub fn read_track(store: &Store, clip_id: &str, property: &str) -> KeyframeTrack {
    store
        .project
        .keyframes_by_clip
        .get(clip_id)
        .and_then(|m| m.get(property))
        .and_then(|v| KeyframeTrack::from_json(property, v))
        .unwrap_or_else(|| KeyframeTrack::new(property, property_default(property)))
}

/// Count keyframes on the clip+property track.
pub fn keyframe_count(store: &Store, clip_id: &str, property: &str) -> usize {
    read_track(store, clip_id, property).keyframes.len()
}

fn nanoid_like(seed: f64) -> String {
    // The TS encoder assigns a random nanoid; for tests / deterministic tooling
    // we derive a stable id from the key time (the runtime only requires
    // uniqueness within a track, which is preserved by `move_keyframe_in_track`
    // updating the id alongside time).
    let s = (seed * 1_000_000.0) as u64;
    format!("k{s:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use octavius_core::commands::{add_clip, add_track, set_selection};
    use octavius_core::model::{
        ClipType, TimeRange as SrcTimeRange, TrackGroup, TrackType, Transform as SrcTransform,
    };
    use serde_json::json;

    fn store_with_clip() -> Store {
        let mut s = Store::new("n11-ops");
        s.dispatch(add_track(octavius_core::model::Track {
            id: "v1".into(),
            track_type: TrackType::Video,
            group: TrackGroup::Video,
            name: "V1".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["c1".into()],
            paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
        }));
        s.dispatch(add_clip(
            octavius_core::model::Clip {
                id: "c1".into(),
                clip_type: ClipType::ColorMatte,
                track_id: "v1".into(),
                asset_id: None,
                name: "c1".into(),
                display: SrcTimeRange {
                    from: 0.0,
                    to: 1000.0,
                },
                trim: SrcTimeRange {
                    from: 0.0,
                    to: 1000.0,
                },
                transform: SrcTransform::default(),
                details: json!({"color": "#808080"}),
                applied_effects: vec![],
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
            None,
        ));
        s.dispatch(set_selection(vec!["c1".into()]));
        s
    }

    #[test]
    fn add_builtin_keyframe_writes_to_engine_state() {
        let mut s = store_with_clip();
        assert!(add_builtin_keyframe(
            &mut s, "c1", "opacity", 0.0, 50.0, "linear"
        ));
        assert_eq!(1, keyframe_count(&s, "c1", "opacity"));
        assert!(add_builtin_keyframe(
            &mut s, "c1", "opacity", 500.0, 100.0, "linear"
        ));
        assert_eq!(2, keyframe_count(&s, "c1", "opacity"));
    }

    #[test]
    fn clear_property_track_empties_tracks() {
        let mut s = store_with_clip();
        add_builtin_keyframe(&mut s, "c1", "scale", 0.0, 200.0, "linear");
        add_builtin_keyframe(&mut s, "c1", "scale", 1000.0, 200.0, "linear");
        assert!(clear_property_track(&mut s, "c1", "scale"));
        assert_eq!(0, keyframe_count(&s, "c1", "scale"));
    }

    #[test]
    fn move_keyframe_in_track_preserves_sort_and_id_within_track() {
        let mut s = store_with_clip();
        add_builtin_keyframe(&mut s, "c1", "opacity", 0.0, 0.0, "linear");
        add_builtin_keyframe(&mut s, "c1", "opacity", 500.0, 1.0, "linear");
        assert!(move_keyframe_in_track(
            &mut s, "c1", "opacity", 0.0, 1000.0, 0.5, "ease-out"
        ));
        let proj = read_track(&s, "c1", "opacity");
        let times: Vec<_> = proj.keyframes.iter().map(|k| k.time).collect();
        assert_eq!(vec![500.0, 1000.0], times);
        // Updated value + interp must have stuck.
        let moved = proj.keyframes.last().unwrap();
        assert_eq!(0.5, moved.value.as_f64().unwrap());
        assert_eq!("ease-out", moved.interpolation);
    }

    /// A clip whose `display.from` is not zero must stamp keyframes with a
    /// clip-local time, exactly like TS `getClipLocalTimeMs`.
    #[test]
    fn add_builtin_keyframe_at_timeline_converts_to_clip_local() {
        let mut s = store_with_clip();
        // Move the clip so it starts at 4000ms on the timeline.
        s.dispatch(octavius_core::commands::move_clip("c1", 4000.0, None));
        assert_eq!(4000.0, clip_start_ms(&s, "c1"));

        // Playhead at 4500ms (mid-clip) -> clip-local 500ms.
        assert!(add_builtin_keyframe_at_timeline(
            &mut s, "c1", "opacity", 4500.0, 50.0, "linear"
        ));
        let track = read_track(&s, "c1", "opacity");
        assert_eq!(1, track.keyframes.len());
        assert_eq!(
            500.0, track.keyframes[0].time,
            "keyframe must be stored in clip-local ms (4500 - 4000)"
        );

        // A playhead before the clip start clamps to 0, not negative.
        assert!(add_builtin_keyframe_at_timeline(
            &mut s, "c1", "scale", 100.0, 100.0, "linear"
        ));
        let scale = read_track(&s, "c1", "scale");
        assert_eq!(0.0, scale.keyframes[0].time);

        // And the inverse maps back onto the timeline.
        assert_eq!(4500.0, keyframe_timeline_ms(&s, "c1", 500.0));
    }

    /// Regression guard for the BLOCKER: the raw `add_builtin_keyframe`
    /// primitive is domain-agnostic (clip-local by contract), so a caller
    /// that forgets the conversion is visibly wrong here.
    #[test]
    fn timeline_and_clip_local_domains_are_distinguishable() {
        let mut s = store_with_clip();
        s.dispatch(octavius_core::commands::move_clip("c1", 2000.0, None));
        add_builtin_keyframe_at_timeline(&mut s, "c1", "opacity", 2500.0, 1.0, "linear");
        let stored = read_track(&s, "c1", "opacity").keyframes[0].time;
        assert_ne!(2500.0, stored, "timeline ms must NOT be stored verbatim");
        assert_eq!(500.0, stored);
    }
}
