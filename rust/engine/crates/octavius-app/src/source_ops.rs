//! N5 Source Control Panel — engine side.
//!
//! Authority: `src/features/editor/panels/source-control-panel.tsx`.
//!
//! This is the independent source monitor: a clip is loaded (dropped from the
//! project/media panel or from the file system), scrubbed on a frame-based
//! timeline with In/Out points, and inserted onto the timeline with the exact
//! TS math. The TS component is React state + a `<video>` element; the native
//! equivalent keeps the same view-state in [`SourceState`] and reproduces the
//! *operations* (frame math, In/Out, insert-to-timeline) rather than the DOM.
//!
//! Frame basis is the TS `DEFAULT_FPS = 30`.

use crate::dispatch::Store;
use crate::timeline_ops::ordered_track_ids;
use octavius_core::commands::{add_clip, add_track};
use octavius_core::model::{
    Clip, ClipType, Project, TimeRange, Track, TrackGroup, TrackType, Transform,
};
use serde_json::json;

/// TS `const DEFAULT_FPS = 30`.
pub const SOURCE_DEFAULT_FPS: f64 = 30.0;

/// TS `SourceControlPanel` `useState` set (the view state; never serialized
/// into the project).
#[derive(Debug, Clone, Default)]
pub struct SourceState {
    pub playing: bool,
    /// Source duration in **milliseconds** (TS keeps seconds; we normalise to
    /// ms so the rest of the engine is consistent — every conversion below is
    /// explicit).
    pub duration_ms: f64,
    pub current_frame: i64,
    pub in_frame: Option<i64>,
    pub out_frame: Option<i64>,
    pub source_src: String,
    pub source_name: String,
    /// `"video"` | `"audio"` | `""` (none).
    pub source_kind: String,
    pub video_width: u32,
    pub video_height: u32,
    pub muted: bool,
}

impl SourceState {
    /// TS `totalFrames = Math.floor(duration * DEFAULT_FPS)` (duration in s).
    pub fn total_frames(&self) -> i64 {
        (self.duration_ms / 1000.0 * SOURCE_DEFAULT_FPS).floor() as i64
    }

    /// TS `inFrameClamped = inFrame !== null ? Math.min(inFrame, totalFrames) : null`.
    pub fn in_frame_clamped(&self) -> Option<i64> {
        let total = self.total_frames();
        self.in_frame.map(|f| f.min(total))
    }

    /// TS `outFrameClamped = outFrame !== null ? Math.min(outFrame, totalFrames) : null`.
    pub fn out_frame_clamped(&self) -> Option<i64> {
        let total = self.total_frames();
        self.out_frame.map(|f| f.min(total))
    }

    /// TS `playheadPct`. Returns 0 when there is no source.
    pub fn playhead_pct(&self) -> f64 {
        let total = self.total_frames();
        if total <= 0 {
            0.0
        } else {
            self.current_frame as f64 / total as f64 * 100.0
        }
    }

    pub fn in_pct(&self) -> Option<f64> {
        let total = self.total_frames();
        self.in_frame_clamped()
            .filter(|_| total > 0)
            .map(|f| f as f64 / total as f64 * 100.0)
    }

    pub fn out_pct(&self) -> Option<f64> {
        let total = self.total_frames();
        self.out_frame_clamped()
            .filter(|_| total > 0)
            .map(|f| f as f64 / total as f64 * 100.0)
    }

    /// TS `frameMarkers`: `markerInterval = max(1, floor(totalFrames/20))`,
    /// every `markerInterval`-th frame from 0..=total; `isSecond = f % 30 === 0`.
    pub fn frame_markers(&self) -> Vec<(i64, bool)> {
        let total = self.total_frames();
        if total <= 0 {
            return vec![];
        }
        let interval = (total as f64 / 20.0).floor().max(1.0) as i64;
        let mut out = Vec::new();
        let mut f = 0;
        while f <= total {
            out.push((f, f % SOURCE_DEFAULT_FPS as i64 == 0));
            f += interval;
        }
        out
    }
}

/// TS `formatTimecode` → `HH:MM:SS:FF`.
pub fn format_timecode(frame: i64, fps: f64) -> String {
    let total_sec = frame as f64 / fps;
    let h = (total_sec / 3600.0).floor() as i64;
    let m = ((total_sec % 3600.0) / 60.0).floor() as i64;
    let s = (total_sec % 60.0).floor() as i64;
    let fr = frame.rem_euclid(fps as i64);
    format!("{h:02}:{m:02}:{s:02}:{fr:02}")
}

/// Load a source from a real media file's probe record (mirrors the TS drop /
/// drag path that sets `sourceSrc`, `sourceName`, `sourceType`, `duration`,
/// and `videoDimensions`).
pub fn load_source_from_probe(
    state: &mut SourceState,
    src: String,
    name: String,
    kind: String,
    duration_ms: f64,
    width: Option<u32>,
    height: Option<u32>,
) {
    state.source_src = src;
    state.source_name = name;
    state.source_kind = kind;
    state.duration_ms = duration_ms;
    state.video_width = width.unwrap_or(1920);
    state.video_height = height.unwrap_or(1080);
    state.current_frame = 0;
    state.in_frame = None;
    state.out_frame = None;
    state.playing = false;
}

/// Clear the loaded source (the "Drop media here" empty state).
pub fn clear_source(state: &mut SourceState) {
    *state = SourceState::default();
}

/// Mirror of TS `buildDragPayload` — the payload the source monitor hands to a
/// timeline drag (used when dragging from the source monitor onto the timeline).
#[derive(Debug, Clone, PartialEq)]
pub struct SourceDragPayload {
    pub src: String,
    pub name: String,
    pub file_type: String,
    pub duration_ms: f64,
    pub trim_from_ms: f64,
    pub trim_to_ms: f64,
    pub has_in_out: bool,
}

pub fn build_drag_payload(
    state: &SourceState,
    file_type: Option<&str>,
) -> Option<SourceDragPayload> {
    if state.source_src.is_empty() || state.source_kind.is_empty() {
        return None;
    }
    let fps = SOURCE_DEFAULT_FPS;
    let in_sec = state
        .in_frame_clamped()
        .map(|f| f as f64 / fps)
        .unwrap_or(0.0);
    let out_sec = state
        .out_frame_clamped()
        .map(|f| f as f64 / fps)
        .unwrap_or_else(|| state.duration_ms / 1000.0);
    let ft = file_type.unwrap_or(&state.source_kind).to_string();
    Some(SourceDragPayload {
        src: state.source_src.clone(),
        name: state.source_name.clone(),
        file_type: ft,
        duration_ms: state.duration_ms,
        trim_from_ms: in_sec * 1000.0,
        trim_to_ms: out_sec * 1000.0,
        has_in_out: state.in_frame.is_some() && state.out_frame.is_some(),
    })
}

fn make_track(id: &str, name: &str, group: TrackGroup, track_type: TrackType, order: i32) -> Track {
    Track {
        id: id.to_string(),
        track_type,
        group,
        name: name.to_string(),
        order,
        locked: false,
        muted: false,
        hidden: false,
        clip_ids: vec![],
        paired_track_id: None, format: None,
    solo: false,
    applied_effects: vec![],
    }
}

/// TS `insertToTimeline(fileType)` — the core source-monitor action.
///
/// * Picks the first track of the matching `trackType` (audio vs video/image);
///   creates one named `A1`/`V1` if none exists, exactly as TS does.
/// * `startMs` = max `display.to` of that track's clips (0 if empty).
/// * `display` = `[startMs, startMs + actualDuration]`, `trim` = `[inSec*1000,
///   inSec*1000 + actualDuration]`, and the recovery bounds
///   `insertionIn`/`insertionOut` carry the In/Out selection actually placed
///   (TS lines 256–333).
///
/// Returns the target track id (useful for assertions); returns `None` when no
/// source is loaded.
pub fn insert_to_timeline(
    store: &mut Store,
    state: &SourceState,
    file_type: Option<&str>,
) -> Option<String> {
    if state.source_src.is_empty() || state.source_kind.is_empty() {
        return None;
    }
    let fps = SOURCE_DEFAULT_FPS;
    let total = state.total_frames();
    let in_frame = state.in_frame.unwrap_or(0);
    let out_frame = state.out_frame.unwrap_or(total);
    let in_sec = in_frame as f64 / fps;
    let out_sec = if state.out_frame.is_some() {
        out_frame as f64 / fps
    } else {
        // TS: outSec = outFrameClamped !== null ? … : duration (s)
        state.duration_ms / 1000.0
    };
    let clip_dur_ms = ((out_sec - in_sec) * 1000.0).max(0.0);
    let actual_ms = if clip_dur_ms > 0.0 {
        clip_dur_ms
    } else {
        // TS: actualDuration = clipDur > 0 ? clipDur : duration * 1000
        state.duration_ms
    };

    let ft = file_type.unwrap_or(&state.source_kind);
    let want_audio = ft == "audio";
    let track_type = if want_audio {
        TrackType::Audio
    } else {
        TrackType::Video
    };

    // TS: orderedTracks.find(t => t.type === trackType) — `ordered_track_ids`
    // reproduces TS `selectOrderedTracks` ordering, so "first" is deterministic.
    let ordered = ordered_track_ids(&store.project);
    let target_id = ordered
        .iter()
        .find(|id| {
            store
                .project
                .tracks
                .get(*id)
                .map(|t| t.track_type == track_type)
                .unwrap_or(false)
        })
        .cloned();

    let target_id = match target_id {
        Some(id) => id,
        None => {
            // TS: createTrack(trackType, {name, order: orderedTracks.length})
            let id = uuid::Uuid::new_v4().to_string();
            let name = if want_audio { "A1" } else { "V1" };
            let group = if want_audio {
                TrackGroup::Audio
            } else {
                TrackGroup::Video
            };
            let order = store.project.tracks.len() as i32;
            let track = make_track(&id, name, group, track_type, order);
            store.dispatch(add_track(track));
            id
        }
    };

    let start_ms = store
        .project
        .tracks
        .get(&target_id)
        .map(|t| {
            t.clip_ids
                .iter()
                .filter_map(|cid| store.project.clips.get(cid))
                .map(|c| c.display.to)
                .fold(0.0_f64, f64::max)
        })
        .unwrap_or(0.0);

    let duration_ms = actual_ms;
    let clip_type = match ft {
        "audio" => ClipType::Audio,
        "image" => ClipType::Image,
        _ => ClipType::Video,
    };
    let width = state.video_width.max(1);
    let height = state.video_height.max(1);
    let name = if state.source_name.is_empty() {
        "Clip".to_string()
    } else {
        state.source_name.clone()
    };
    let clip = Clip {
        id: uuid::Uuid::new_v4().to_string(),
        clip_type,
        track_id: target_id.clone(),
        asset_id: None,
        name: name.clone(),
        display: TimeRange {
            from: start_ms,
            to: start_ms + duration_ms,
        },
        trim: TimeRange {
            from: in_sec * 1000.0,
            to: in_sec * 1000.0 + duration_ms,
        },
        transform: Transform::default(),
        details: json!({
            "src": state.source_src,
            "width": width,
            "height": height,
            "originalWidth": width,
            "originalHeight": height,
            "name": name,
            "duration": actual_ms / 1000.0,
        }),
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
        source_fps: Some(fps),
        source_duration: Some(state.duration_ms / 1000.0),
        insertion_in: Some(in_sec * 1000.0),
        insertion_out: Some(in_sec * 1000.0 + duration_ms),
    };

    store.dispatch(add_clip(clip, Some(target_id.clone())));
    Some(target_id)
}

/// Convenience: does this project have any track of the given type?
pub fn has_track_of_type(project: &Project, audio: bool) -> bool {
    project.tracks.values().any(|t| {
        t.track_type == TrackType::Audio && audio || t.track_type != TrackType::Audio && !audio
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Clip` does not derive `Default` (it has many optional fields), so the
    /// test builds the remaining fields from one base value.
    fn base_clip() -> Clip {
        Clip {
            id: String::new(),
            clip_type: ClipType::Video,
            track_id: String::new(),
            asset_id: None,
            name: String::new(),
            display: TimeRange { from: 0.0, to: 0.0 },
            trim: TimeRange { from: 0.0, to: 0.0 },
            transform: Transform::default(),
            details: serde_json::json!({}),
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
        }
    }

    fn audio_state(duration_ms: f64) -> SourceState {
        SourceState {
            duration_ms,
            source_src: "file://boom.wav".into(),
            source_name: "boom.wav".into(),
            source_kind: "audio".into(),
            ..Default::default()
        }
    }

    #[test]
    fn total_frames_and_clamps_match_ts() {
        // 500 ms @ 30 fps → 15 frames.
        let s = audio_state(500.0);
        assert_eq!(s.total_frames(), 15);
        // in at 3, out at 9 → both within 15; no clamp needed.
        let mut s2 = s.clone();
        s2.in_frame = Some(3);
        s2.out_frame = Some(9);
        assert_eq!(s2.in_frame_clamped(), Some(3));
        assert_eq!(s2.out_frame_clamped(), Some(9));
        // out beyond total clamps to total.
        s2.out_frame = Some(99);
        assert_eq!(s2.out_frame_clamped(), Some(15));
    }

    #[test]
    fn frame_markers_interval_and_second_ticks() {
        let s = audio_state(1000.0); // 30 frames
        let marks = s.frame_markers();
        // interval = max(1, floor(30/20)) = 1 → 0..=30 inclusive.
        assert_eq!(marks.len(), 31);
        // frame 0 and 30 are seconds (multiples of 30).
        assert!(marks[0].1);
        assert!(marks[30].1);
        assert!(!marks[1].1);
    }

    #[test]
    fn format_timecode_pads_and_wraps_seconds() {
        // frame 30 @ 30 fps = 1.0 s → 00:00:01:00.
        assert_eq!(format_timecode(30, 30.0), "00:00:01:00");
        assert_eq!(format_timecode(0, 30.0), "00:00:00:00");
        assert_eq!(format_timecode(59, 30.0), "00:00:01:29");
    }

    #[test]
    fn insert_without_in_out_uses_full_duration() {
        let mut store = Store::new("t");
        let s = audio_state(500.0);
        let tid = insert_to_timeline(&mut store, &s, None).expect("returns track id");
        // Cold-open has A1; an audio source lands there.
        let track = store.project.tracks.get(&tid).unwrap();
        assert_eq!(track.track_type, TrackType::Audio);
        assert_eq!(track.clip_ids.len(), 1);
        let clip = &store.project.clips[&track.clip_ids[0]];
        // display 0..500, trim 0..500, source duration recorded.
        assert_eq!(
            clip.display,
            TimeRange {
                from: 0.0,
                to: 500.0
            }
        );
        assert_eq!(
            clip.trim,
            TimeRange {
                from: 0.0,
                to: 500.0
            }
        );
        assert_eq!(clip.insertion_in, Some(0.0));
        assert_eq!(clip.insertion_out, Some(500.0));
        assert_eq!(clip.source_duration, Some(0.5));
        assert_eq!(clip.details["duration"], 0.5);
    }

    #[test]
    fn insert_with_in_out_subranges_display_and_trim() {
        let mut store = Store::new("t");
        // Add a pre-existing clip on A1 so startMs is computed from max display.to.
        let a1 = store
            .project
            .tracks
            .values()
            .find(|t| t.track_type == TrackType::Audio)
            .unwrap()
            .id
            .clone();
        let mut existing = base_clip();
        existing.id = "pre".into();
        existing.clip_type = ClipType::Audio;
        existing.track_id = a1.clone();
        existing.name = "pre".into();
        existing.display = TimeRange {
            from: 0.0,
            to: 100.0,
        };
        existing.trim = TimeRange {
            from: 0.0,
            to: 100.0,
        };
        store.dispatch(add_clip(existing, Some(a1.clone())));

        let mut s = audio_state(500.0);
        s.in_frame = Some(3); // 0.1 s
        s.out_frame = Some(9); // 0.3 s
        let tid = insert_to_timeline(&mut store, &s, None).expect("returns track id");
        assert_eq!(tid, a1);
        let track = store.project.tracks.get(&tid).unwrap();
        assert_eq!(track.clip_ids.len(), 2);
        let clip = store
            .project
            .clips
            .get(track.clip_ids.last().unwrap())
            .unwrap();
        // startMs = max display.to = 100 (existing clip).
        assert_eq!(
            clip.display,
            TimeRange {
                from: 100.0,
                to: 300.0
            }
        );
        // trim = inSec*1000 .. inSec*1000 + 200 = 100..300.
        assert_eq!(
            clip.trim,
            TimeRange {
                from: 100.0,
                to: 300.0
            }
        );
        assert_eq!(clip.insertion_in, Some(100.0));
        assert_eq!(clip.insertion_out, Some(300.0));
        let dur: f64 = clip.details["duration"].as_f64().unwrap();
        assert!((dur - 0.2).abs() < 1e-9, "duration {dur} ≈ 0.2s");
    }

    #[test]
    fn insert_video_without_audio_track_is_created() {
        let mut store = Store::new("t");
        // Remove every video track so the source monitor must create one.
        let video_ids: Vec<String> = store
            .project
            .tracks
            .values()
            .filter(|t| t.track_type == TrackType::Video)
            .map(|t| t.id.clone())
            .collect();
        for id in video_ids {
            store.project.tracks.remove(&id);
            store
                .project
                .sequences
                .get_mut(&store.project.root_sequence_id)
                .unwrap()
                .track_ids
                .retain(|x| x != &id);
        }
        let mut s = audio_state(300.0);
        s.source_kind = "video".into();
        s.source_src = "file://clip.mp4".into();
        s.source_name = "clip.mp4".into();
        let tid = insert_to_timeline(&mut store, &s, None).expect("returns track id");
        assert_eq!(
            store.project.tracks.get(&tid).unwrap().track_type,
            TrackType::Video
        );
        // clip landed on the newly created V1.
        assert_eq!(store.project.tracks.get(&tid).unwrap().clip_ids.len(), 1);
    }

    #[test]
    fn insert_no_source_is_a_noop() {
        let mut store = Store::new("t");
        let s = SourceState::default();
        assert!(insert_to_timeline(&mut store, &s, None).is_none());
    }
}
