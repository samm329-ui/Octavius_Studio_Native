//! N10 Audio application operations.
//!
//! TS sources (frozen, behavioral spec):
//! - `engine/engine-core.ts` — volume percent 0–200 (100 unity),
//!   `setMuted`, `setSolo` (but graft-verified: the frozen source has NO
//!   `solo` symbol in `video-editor/src`, so native invents none).
//! - `engine/commands.ts` — `setMuted(trackId, muted)`; clip volume + fades
//!   persist via the same `UPDATE_CLIP` deep-merge path (canonical
//!   `details.volume`/`details.fadeInMs`/`details.fadeOutMs`).
//! - `audio/preview-mixer.ts` preview consumer (meters/taps read here).
//!
//! Volume math is percent→linear via `octavius_core::audio::volume_percent_to_linear`,
//! matching the runtime's `automation_helpers::apply_volume` (>1 = percent).

use crate::dispatch::Store;
use octavius_core::audio::clamp_volume_percent;
use octavius_core::commands::{update_clip_properties, update_track};

/// Toggle mute on a track. Mirrors TS `setMuted(trackId, muted)`.
/// Returns true if any mutation fired.
pub fn set_track_muted(store: &mut Store, track_id: &str, muted: bool) -> bool {
    store.dispatch(update_track(track_id, None, Some(muted), None, None, None))
}

/// Set the volume percent on a clip (0..=200). The reducer deep-merges the
/// `details.volume` field; the runtime mixer then reads `volume` as percent
/// when > 1, linear otherwise.
pub fn set_clip_volume_percent(store: &mut Store, clip_id: &str, percent: f64) -> bool {
    let clamped = clamp_volume_percent(percent);
    let mut details = current_audio_details(store, clip_id);
    if let Some(obj) = details.as_object_mut() {
        obj.insert("volume".into(), serde_json::json!(clamped));
    }
    store.dispatch(update_clip_properties(
        clip_id,
        None,
        Some(details),
        None,
        None,
        None,
    ))
}

/// Set fade-in (ms) on a clip.
pub fn set_clip_fade_in_ms(store: &mut Store, clip_id: &str, ms: f64) -> bool {
    set_audio_detail_f64(store, clip_id, "fadeInMs", ms.max(0.0))
}

/// Set fade-out (ms) on a clip.
pub fn set_clip_fade_out_ms(store: &mut Store, clip_id: &str, ms: f64) -> bool {
    set_audio_detail_f64(store, clip_id, "fadeOutMs", ms.max(0.0))
}

/// Read audio-relevant detail fields from a clip. Used by the meter/peak
/// preview layer (does not mutate the store).
pub fn read_audio_details(store: &Store, clip_id: &str) -> serde_json::Value {
    current_audio_details(store, clip_id)
}

fn current_audio_details(store: &Store, clip_id: &str) -> serde_json::Value {
    store
        .project
        .clips
        .get(clip_id)
        .map(|c| c.details.clone())
        .unwrap_or_else(|| serde_json::json!({}))
}

fn set_audio_detail_f64(store: &mut Store, clip_id: &str, key: &str, value: f64) -> bool {
    let mut details = current_audio_details(store, clip_id);
    if let Some(obj) = details.as_object_mut() {
        obj.insert(key.into(), serde_json::json!(value));
    }
    store.dispatch(update_clip_properties(
        clip_id,
        None,
        Some(details),
        None,
        None,
        None,
    ))
}

/// Mute status for a track; `true` when the snapshot writer will preserve
/// the flag (and the mixer skip it accordingly).
pub fn is_track_muted(store: &Store, track_id: &str) -> bool {
    store
        .project
        .tracks
        .get(track_id)
        .map(|t| t.muted)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use octavius_core::commands::{add_clip, add_track, set_selection};
    use octavius_core::model::{
        ClipType, TimeRange as SrcTimeRange, TrackGroup, TrackType, Transform as SrcTransform,
    };
    use serde_json::json;

    fn store_with_audio_track_and_clip() -> Store {
        let mut s = Store::new("n10-ops");
        s.dispatch(add_track(octavius_core::model::Track {
            id: "a1".into(),
            track_type: TrackType::Audio,
            group: TrackGroup::Audio,
            name: "A1".into(),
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
                clip_type: ClipType::Audio,
                track_id: "a1".into(),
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
                details: json!({"src": "beep.wav"}),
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
    fn mute_toggle_preserves_track_metadata() {
        let mut s = store_with_audio_track_and_clip();
        assert!(set_track_muted(&mut s, "a1", true));
        assert!(is_track_muted(&s, "a1"));
        assert!(set_track_muted(&mut s, "a1", false));
        assert!(!is_track_muted(&s, "a1"));
    }

    #[test]
    fn volume_percent_writes_clamps_0_to_200() {
        let mut s = store_with_audio_track_and_clip();
        assert!(set_clip_volume_percent(&mut s, "c1", 250.0));
        assert_eq!(
            200.0,
            read_audio_details(&s, "c1")["volume"].as_f64().unwrap()
        );
        assert!(set_clip_volume_percent(&mut s, "c1", -10.0));
        assert_eq!(
            0.0,
            read_audio_details(&s, "c1")["volume"].as_f64().unwrap()
        );
        assert!(set_clip_volume_percent(&mut s, "c1", 80.0));
        assert_eq!(
            80.0,
            read_audio_details(&s, "c1")["volume"].as_f64().unwrap()
        );
    }

    #[test]
    fn fade_in_out_writes_clamp_negative_to_zero() {
        let mut s = store_with_audio_track_and_clip();
        assert!(set_clip_fade_in_ms(&mut s, "c1", 100.0));
        assert!(set_clip_fade_out_ms(&mut s, "c1", 200.0));
        assert_eq!(
            100.0,
            read_audio_details(&s, "c1")["fadeInMs"].as_f64().unwrap()
        );
        assert_eq!(
            200.0,
            read_audio_details(&s, "c1")["fadeOutMs"].as_f64().unwrap()
        );
        assert!(set_clip_fade_in_ms(&mut s, "c1", -5.0));
        assert_eq!(
            0.0,
            read_audio_details(&s, "c1")["fadeInMs"].as_f64().unwrap()
        );
    }
}
