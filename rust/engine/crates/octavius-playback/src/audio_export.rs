//! N10 audio export bridge.
//!
//! Live `Project` → runtime `ExportSnapshot` for `ner-audio`'s `AudioMixer`,
//! plus the native meter/peak helpers that `octavius-app` and the monitor
//! consume (the TS analogue lives in `audio/preview-mixer.ts`).
//!
//! TS sources (frozen):
//! - `render/shared/features/audio-feature.ts` — `details.volume` percent
//!   0–200 (100 = unity); `fadeInMs`/`fadeOutMs` defaults 0.
//! - `render/export/audio-renderer.ts` — fade-in `0→volume` over
//!   `[startMs, startMs+fadeInMs]`, fade-out `volume→0` over
//!   `[trimToMs-fadeOutMs, trimToMs]`.
//! - TS track `muted` honors mixer (0 dB contribution when true); TS
//!   track `solo` is honored as isolation (only soloed tracks render unless
//!   nothing is soloed); mute always wins over solo.
//! - Track insert chains (`Track.appliedEffects`) are applied post-mix per
//!   track, after the clip racks and before the master bus.
//! - `ExportClip`/`ExportTrack` (`ner_protocol::snapshot`) are the only
//!   shapes `AudioMixer::render_audio` reads; we mirror them here.
//!
//! The writer is sound-faithful: same clip ordering as
//! `project_to_state` (deterministic by `display.from,id`), same `muted`
//! semantics, same percent→linear via the runtime's
//! `automation_helpers::apply_volume` (>1 = percent, ≤1 = linear). We
//! deliberately preserve the engine's percent convention rather than
//! inventing a separate gain domain.

use std::collections::HashMap;

use ner_protocol::snapshot::{
    Background, Effect, ExportClip, ExportSnapshot, ExportTrack, Font, GlobalGrading, TimeRange,
    Transform,
};
use octavius_core::model::{Clip, ClipType, Project, Track};

use crate::scene::{
    details_map, scene_canvas, scene_fps, select_duration_ms, DEFAULT_DURATION_MS, DEFAULT_FPS,
};

/// Snapshot name/version/canonical ids (kept stable across writers).
pub const SNAPSHOT_VERSION: u32 = 2;
pub const SNAPSHOT_ID: &str = "octavius-audio-export";
pub const AUDIO_TARGET_RATE: u32 = 48_000;
pub const AUDIO_TARGET_CHANNELS: u16 = 2;

/// Convert `u32` fps + duration_ms → total_frames (one shot authoritative).
pub fn total_frames(fps: f64, duration_ms: f64) -> u32 {
    let dur = if duration_ms > 0.0 {
        duration_ms
    } else {
        DEFAULT_DURATION_MS
    };
    let safe_fps = if fps > 0.0 { fps } else { DEFAULT_FPS };
    ((dur / 1000.0) * safe_fps).round().max(1.0) as u32
}

fn canonical_clip_details(clip: &Clip) -> HashMap<String, serde_json::Value> {
    // Export-time details: pass through unchanged. Audio values come from the
    // editor (`volume` percent, `fadeInMs`/`fadeOutMs`, `src`, `playbackRate`,
    // `timeRemap`); the runtime reads them verbatim with `automation_helpers`
    // percent-/linear-aware semantics (see `apply_volume`).
    let mut d = details_map(clip);
    if !d.contains_key("volume") {
        d.insert("volume".into(), serde_json::json!(100));
    }
    if !d.contains_key("fadeInMs") {
        d.insert("fadeInMs".into(), serde_json::json!(0));
    }
    if !d.contains_key("fadeOutMs") {
        d.insert("fadeOutMs".into(), serde_json::json!(0));
    }
    d
}

fn format_str(f: &octavius_core::model::AudioTrackFormat) -> &'static str {
    use octavius_core::model::AudioTrackFormat;
    match f {
        AudioTrackFormat::Stereo => "stereo",
        AudioTrackFormat::Mono => "mono",
        AudioTrackFormat::Adaptive => "adaptive",
        AudioTrackFormat::FivePointOne => "5.1",
    }
}

fn snapshot_track(t: &Track) -> ExportTrack {
    ExportTrack {
        id: t.id.clone(),
        track_type: track_type_str(&t.track_type).to_string(),
        group: "".into(),
        name: t.name.clone(),
        order: t.order.max(0) as u32,
        locked: false,
        muted: t.muted,
        hidden: t.hidden,
        clip_ids: t.clip_ids.clone(),
        format: t.format.as_ref().map(|f| format_str(f).to_string()),
        solo: t.solo,
        effects: t
            .applied_effects
            .iter()
            .map(|e| Effect {
                id: e.id.clone(),
                kind: e.kind.clone(),
                params: e
                    .params
                    .as_object()
                    .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                    .unwrap_or_default(),
                enabled: e.enabled,
            })
            .collect(),
    }
}

fn track_type_str(t: &octavius_core::model::TrackType) -> &'static str {
    use octavius_core::model::TrackType;
    match t {
        TrackType::Video => "video",
        TrackType::Audio => "audio",
        TrackType::Text => "text",
        TrackType::Caption => "caption",
        TrackType::Overlay => "overlay",
        TrackType::MotionGraphic => "motion-graphic",
    }
}

fn clip_type_str(t: &ClipType) -> Option<&'static str> {
    match t {
        ClipType::Video => Some("video"),
        ClipType::Audio => Some("audio"),
        ClipType::Image => Some("image"),
        ClipType::Text => Some("text"),
        ClipType::Caption => Some("caption"),
        ClipType::Shape => Some("shape"),
        ClipType::Overlay => Some("overlay"),
        ClipType::ColorMatte => Some("colormatte"),
        ClipType::Adjustment => Some("adjustment"),
        ClipType::Transition | ClipType::MotionGraphic => None,
    }
}

fn snapshot_clips(project: &Project) -> Vec<ExportClip> {
    let mut ordered: Vec<&Clip> = project.clips.values().collect();
    ordered.sort_by(|a, b| {
        a.display
            .from
            .partial_cmp(&b.display.from)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.id.cmp(&b.id))
    });
    ordered
        .into_iter()
        .filter_map(|c| {
            let clip_type = clip_type_str(&c.clip_type)?;
            let details = canonical_clip_details(c);
            Some(ExportClip {
                id: c.id.clone(),
                clip_type: clip_type.into(),
                track_id: c.track_id.clone(),
                name: c.name.clone(),
                display: TimeRange {
                    from: c.display.from,
                    to: c.display.to,
                },
                trim: TimeRange {
                    from: c.trim.from,
                    to: c.trim.to,
                },
                transform: Transform {
                    x: c.transform.x,
                    y: c.transform.y,
                    scale_x: c.transform.scale_x,
                    scale_y: c.transform.scale_y,
                    rotate: c.transform.rotate,
                    opacity: c.transform.opacity,
                    flip_x: c.transform.flip_x,
                    flip_y: c.transform.flip_y,
                    anchor_x: c.transform.anchor_x,
                    anchor_y: c.transform.anchor_y,
                },
                details,
                applied_effects: c
                    .applied_effects
                    .iter()
                    .map(|e| Effect {
                        id: e.id.clone(),
                        kind: e.kind.clone(),
                        params: e
                            .params
                            .as_object()
                            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                            .unwrap_or_default(),
                        enabled: e.enabled,
                    })
                    .collect(),
                keyframe_ids: c.keyframe_ids.clone(),
                source_fps: c.source_fps,
                source_duration: c.source_duration,
                is_merged: Some(c.is_merged),
                merged_clip_data: None,
            })
        })
        .collect()
}

/// Project → audio `ExportSnapshot`. Deterministic (clip order = project_to_state
/// sort), no font catalog required (audio mix never renders glyphs).
pub fn project_to_audio_snapshot(project: &Project) -> ExportSnapshot {
    let fps = scene_fps(project);
    let (width, height) = scene_canvas(project);
    let duration_ms = {
        let natural: f64 = project
            .clips
            .values()
            .map(|c| c.display.to)
            .fold(0.0, f64::max)
            .round();
        if natural > 0.0 {
            natural
        } else {
            select_duration_ms(project)
        }
    };
    let total = total_frames(fps, duration_ms);

    let mut tracks: Vec<ExportTrack> = project.tracks.values().map(snapshot_track).collect();
    tracks.sort_by_key(|t| t.order);

    let clips = snapshot_clips(project);
    let keyframes = build_keyframes_by_clip(project);

    let params: HashMap<String, serde_json::Value> = project
        .global_grading
        .params
        .as_object()
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default();

    let mut fonts: Vec<Font> = project
        .fonts
        .iter()
        .map(|f| Font {
            name: f.name.clone(),
            post_script_name: f.post_script_name.clone(),
            url: f.url.clone(),
        })
        .collect();
    if fonts.is_empty() {
        fonts.push(Font {
            name: "Inter".into(),
            post_script_name: "Inter-Regular".into(),
            url: None,
        });
    }

    ExportSnapshot {
        version: SNAPSHOT_VERSION,
        evaluator_version: SNAPSHOT_VERSION,
        scene_revision: 1,
        id: SNAPSHOT_ID.into(),
        name: project.name.clone(),
        fps,
        width,
        height,
        duration_ms,
        start_frame: 0,
        end_frame: total,
        total_frames: total,
        background: Background {
            bg_type: "color".into(),
            value: project.background.value.clone(),
        },
        tracks,
        clips,
        transitions: Vec::new(),
        keyframes_by_clip: keyframes,
        fonts,
        master_volume: project.master_volume,
        global_grading: GlobalGrading {
            enabled: project.global_grading.enabled,
            params,
        },
    }
}

/// Build `keyframesByClip` from `project.keyframes_by_clip` (canonical
/// property tracks: `volume`, `playbackRate`, `timeRemap`, plus
/// `effect.{id}.{param}`).
fn build_keyframes_by_clip(
    project: &Project,
) -> HashMap<String, HashMap<String, ner_protocol::snapshot::ExportKeyframeTrack>> {
    use ner_protocol::snapshot::ExportKeyframeTrack;
    let mut out: HashMap<String, HashMap<String, ExportKeyframeTrack>> = HashMap::new();
    for (clip_id, value) in &project.keyframes_by_clip {
        let Some(track_map) = value.as_object() else {
            continue;
        };
        let inner = out.entry(clip_id.clone()).or_default();
        for (prop, raw) in track_map {
            let fallback_default = track_default(project, clip_id, prop);
            if let Some(track) = keyframe_track_from_json(clip_id, prop, raw, fallback_default) {
                inner.insert(prop.clone(), track);
            }
        }
    }
    out
}

/// Parse ONE serialized keyframe track into its snapshot form.
///
/// Two shapes exist in the wild and BOTH must ingest:
///   - canonical editor/reducer shape — an object
///     `{ property, keyframes: [...], defaultValue, valueTypeName? }`
///   - legacy shape — a bare keyframe array
///
/// The canonical shape is what `Project.keyframes_by_clip` actually holds for
/// real projects (`octavius_core::keyframes::KeyframeTrack::to_json`), so
/// requiring an array silently dropped every automation track and made native
/// playback/export evaluate static values only.
///
/// Returns `None` when the value is neither shape or carries no keyframe list.
pub fn keyframe_track_from_json(
    clip_id: &str,
    property: &str,
    raw: &serde_json::Value,
    fallback_default: f64,
) -> Option<ner_protocol::snapshot::ExportKeyframeTrack> {
    use ner_protocol::snapshot::{ExportKeyframeTrack, Keyframe};

    let (list, default_value, value_type_name) = match raw {
        serde_json::Value::Array(list) => (list.as_slice(), fallback_default, None),
        serde_json::Value::Object(obj) => {
            let list = obj.get("keyframes")?.as_array()?;
            let default_value = obj
                .get("defaultValue")
                .or_else(|| obj.get("default_value"))
                .and_then(|v| v.as_f64())
                .unwrap_or(fallback_default);
            let value_type_name = obj
                .get("valueTypeName")
                .or_else(|| obj.get("value_type_name"))
                .and_then(|v| v.as_str())
                .map(String::from);
            (list.as_slice(), default_value, value_type_name)
        }
        _ => return None,
    };

    let mut keys: Vec<Keyframe> = Vec::with_capacity(list.len());
    for (i, k) in list.iter().enumerate() {
        if !k.is_object() {
            continue;
        }
        let time = k.get("time").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let value = k.get("value").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let interpolation = k
            .get("interpolation")
            .and_then(|v| v.as_str())
            .unwrap_or("linear")
            .to_string();
        let id = k
            .get("id")
            .and_then(|v| v.as_str())
            .map(String::from)
            .unwrap_or_else(|| format!("{clip_id}:{property}:{i}"));
        // Per-segment interpolation decides the audible curve (the editor
        // treats the LEFT keyframe's outgoing mode as authoritative), so it
        // must survive the boundary or easing silently degrades to `linear`.
        let outgoing_interpolation = k
            .get("outgoingInterpolation")
            .or_else(|| k.get("outgoing_interpolation"))
            .and_then(|v| v.as_str())
            .map(String::from);
        let incoming_interpolation = k
            .get("incomingInterpolation")
            .or_else(|| k.get("incoming_interpolation"))
            .and_then(|v| v.as_str())
            .map(String::from);
        // The editor writes `presetRef: {id, params}`; snapshot/export writers
        // use `presetId`/`presetParams`; older data used a bare `preset`.
        let preset_ref = k.get("presetRef");
        let preset_id = k
            .get("presetId")
            .and_then(|v| v.as_str())
            .or_else(|| {
                preset_ref
                    .and_then(|r| r.get("id"))
                    .and_then(|v| v.as_str())
            })
            .or_else(|| k.get("preset").and_then(|v| v.as_str()))
            .map(String::from);
        let preset_params = json_preset_params(k.get("presetParams"))
            .or_else(|| preset_ref.and_then(|r| json_preset_params(r.get("params"))));
        keys.push(Keyframe {
            id,
            time,
            value,
            interpolation,
            handles: json_handles(k.get("handles")),
            outgoing_interpolation,
            incoming_interpolation,
            out_handle: json_handle(k.get("outHandle").or_else(|| k.get("out_handle"))),
            in_handle: json_handle(k.get("inHandle").or_else(|| k.get("in_handle"))),
            preset_id,
            preset_params,
        });
    }
    // Sort by time so the runtime sees a monotonic track.
    keys.sort_by(|a, b| {
        a.time
            .partial_cmp(&b.time)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.id.cmp(&b.id))
    });

    Some(ExportKeyframeTrack {
        property: property.to_string(),
        keyframes: keys,
        default_value,
        value_type_name: value_type_name.or_else(|| Some("number".into())),
    })
}

fn json_handle(v: Option<&serde_json::Value>) -> Option<ner_protocol::snapshot::KeyframeHandle> {
    let a = v?.as_array()?;
    if a.len() != 2 {
        return None;
    }
    Some([a[0].as_f64()?, a[1].as_f64()?])
}

fn json_handles(
    v: Option<&serde_json::Value>,
) -> Option<ner_protocol::snapshot::KeyframeHandles> {
    let o = v?.as_object()?;
    let h = ner_protocol::snapshot::KeyframeHandles {
        r#in: json_handle(o.get("in")),
        out: json_handle(o.get("out")),
    };
    if h.r#in.is_none() && h.out.is_none() {
        None
    } else {
        Some(h)
    }
}

fn json_preset_params(
    v: Option<&serde_json::Value>,
) -> Option<std::collections::HashMap<String, f64>> {
    let o = v?.as_object()?;
    let m: std::collections::HashMap<String, f64> = o
        .iter()
        .filter_map(|(k, v)| v.as_f64().map(|n| (k.clone(), n)))
        .collect();
    if m.is_empty() {
        None
    } else {
        Some(m)
    }
}

fn track_default(project: &Project, clip_id: &str, prop: &str) -> f64 {
    if let Some(clip) = project.clips.get(clip_id) {
        match prop {
            "volume" => octavius_core::audio::volume_percent_to_linear(clip_volume_percent(clip)),
            "playbackRate" => clip
                .details
                .get("playbackRate")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0),
            "timeRemap" => clip
                .details
                .get("timeRemap")
                .and_then(|v| v.as_f64())
                .unwrap_or(100.0),
            other if other.starts_with("effect.") => 0.0,
            _ => 0.0,
        }
    } else {
        0.0
    }
}

fn clip_volume_percent(clip: &Clip) -> f64 {
    clip.details
        .get("volume")
        .and_then(|v| v.as_f64())
        .unwrap_or(100.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use octavius_core::model::{
        create_empty_project, AppliedEffect, TimeRange as SrcTimeRange, TrackGroup,
        TrackType as SrcTrackType, Transform as SrcTransform,
    };
    use serde_json::json;

    fn project_with_track_and_clip() -> Project {
        let mut p = create_empty_project("n10");
        p.tracks.insert(
            "a1".into(),
            octavius_core::model::Track {
                id: "a1".into(),
                track_type: SrcTrackType::Audio,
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
            },
        );
        p.clips.insert(
            "c1".into(),
            octavius_core::model::Clip {
                id: "c1".into(),
                clip_type: ClipType::Audio,
                track_id: "a1".into(),
                asset_id: Some("asset-1".into()),
                name: "c1".into(),
                display: SrcTimeRange {
                    from: 0.0,
                    to: 2000.0,
                },
                trim: SrcTimeRange {
                    from: 0.0,
                    to: 2000.0,
                },
                transform: SrcTransform::default(),
                details: json!({
                    "src": "beep.wav",
                    "volume": 80,
                    "fadeInMs": 100,
                    "fadeOutMs": 250,
                    "playbackRate": 1.0,
                }),
                applied_effects: vec![AppliedEffect {
                    id: "ef1".into(),
                    kind: "amplify-gain".into(),
                    params: json!({"gainDb": 0.0}),
                    enabled: true,
                }],
                effect_ids: vec!["ef1".into()],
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
        p
    }

    #[test]
    fn snapshot_writer_emits_canonical_audio_clip_with_defaults() {
        let p = project_with_track_and_clip();
        let snap = project_to_audio_snapshot(&p);
        assert_eq!(SNAPSHOT_ID, snap.id);
        assert_eq!(2, snap.version);
        let audio_clip = snap
            .clips
            .iter()
            .find(|c| c.id == "c1")
            .expect("audio clip");
        assert_eq!("audio", audio_clip.clip_type);
        assert_eq!(
            Some(80.0),
            audio_clip.details.get("volume").and_then(|v| v.as_f64())
        );
        assert_eq!(
            Some(100.0),
            audio_clip.details.get("fadeInMs").and_then(|v| v.as_f64())
        );
        assert_eq!(
            Some(250.0),
            audio_clip.details.get("fadeOutMs").and_then(|v| v.as_f64())
        );
        assert_eq!(
            Some("beep.wav".to_string()),
            audio_clip
                .details
                .get("src")
                .and_then(|v| v.as_str())
                .map(String::from)
        );
        assert_eq!(1, audio_clip.applied_effects.len());
        let track = snap.tracks.iter().find(|t| t.id == "a1").unwrap();
        assert_eq!("audio", track.track_type);
        assert!(!track.muted);
    }

    #[test]
    fn snapshot_default_clip_volume_is_percent_100_unity() {
        let mut p = project_with_track_and_clip();
        p.clips.get_mut("c1").unwrap().details = json!({"src": "x.wav"});
        let snap = project_to_audio_snapshot(&p);
        let c = snap.clips.iter().find(|c| c.id == "c1").unwrap();
        assert_eq!(
            Some(100.0),
            c.details.get("volume").and_then(|v| v.as_f64())
        );
        assert_eq!(
            Some(0.0),
            c.details.get("fadeInMs").and_then(|v| v.as_f64())
        );
        assert_eq!(
            Some(0.0),
            c.details.get("fadeOutMs").and_then(|v| v.as_f64())
        );
    }

    #[test]
    fn muted_audio_track_remains_in_snapshot_but_mixer_will_skip() {
        let mut p = project_with_track_and_clip();
        p.tracks.get_mut("a1").unwrap().muted = true;
        let snap = project_to_audio_snapshot(&p);
        let t = snap.tracks.iter().find(|t| t.id == "a1").unwrap();
        assert!(t.muted, "writer must preserve muted flag (mixer honors it)");
    }

    #[test]
    fn keyframes_by_clip_passed_through_under_volume_property() {
        let mut p = project_with_track_and_clip();
        p.keyframes_by_clip.insert(
            "c1".into(),
            json!({"volume": [
                {"id":"k0","time":0,"value":0.5,"interpolation":"linear","outHandle":null,"inHandle":null,"preset":null},
                {"id":"k1","time":500,"value":1.5,"interpolation":"ease-in","outHandle":null,"inHandle":null,"preset":null}
            ]}),
        );
        let snap = project_to_audio_snapshot(&p);
        let track = snap
            .keyframes_by_clip
            .get("c1")
            .and_then(|m| m.get("volume"))
            .expect("volume track");
        assert_eq!(2, track.keyframes.len());
        assert_eq!(0.0, track.keyframes[0].time);
        assert_eq!(500.0, track.keyframes[1].time);
    }

    #[test]
    fn canonical_object_track_ingests_with_all_metadata() {
        // The shape `Project.keyframes_by_clip` ACTUALLY holds for real
        // projects (`octavius_core::keyframes::KeyframeTrack::to_json`).
        let mut p = project_with_track_and_clip();
        p.keyframes_by_clip.insert(
            "c1".into(),
            json!({
                "effect.ef1.gainDb": {
                    "property": "effect.ef1.gainDb",
                    "keyframes": [
                        {
                            "id": "k0",
                            "time": 0,
                            "value": 0.0,
                            "interpolation": "linear",
                            "outgoingInterpolation": "hold",
                            "incomingInterpolation": "ease-in",
                            "outHandle": [0.3, 0.7],
                            "inHandle": [0.7, 0.3],
                            "presetRef": { "id": "quadIn", "params": { "amp": 1.5 } }
                        },
                        { "id": "k1", "time": 500, "value": 6.0, "interpolation": "ease-out" }
                    ],
                    "defaultValue": 2.5,
                    "valueTypeName": "number"
                }
            }),
        );

        let snap = project_to_audio_snapshot(&p);
        let track = snap
            .keyframes_by_clip
            .get("c1")
            .and_then(|m| m.get("effect.ef1.gainDb"))
            .expect("canonical object-shaped effect track must ingest");

        assert_eq!(2, track.keyframes.len());
        assert_eq!(2.5, track.default_value);
        assert_eq!(Some("number"), track.value_type_name.as_deref());
        let k0 = &track.keyframes[0];
        assert_eq!(Some("hold"), k0.outgoing_interpolation.as_deref());
        assert_eq!(Some("ease-in"), k0.incoming_interpolation.as_deref());
        assert_eq!(Some([0.3, 0.7]), k0.out_handle);
        assert_eq!(Some([0.7, 0.3]), k0.in_handle);
        assert_eq!(Some("quadIn"), k0.preset_id.as_deref());
        assert_eq!(
            Some(1.5),
            k0.preset_params
                .as_ref()
                .and_then(|m| m.get("amp"))
                .copied()
        );
    }

    #[test]
    fn legacy_array_and_canonical_object_shapes_yield_the_same_track() {
        let mut legacy_project = project_with_track_and_clip();
        legacy_project.keyframes_by_clip.insert(
            "c1".into(),
            json!({"volume": [
                {"id":"k0","time":0,"value":0.5,"interpolation":"linear"},
                {"id":"k1","time":500,"value":1.5,"interpolation":"ease-in"}
            ]}),
        );
        let legacy = project_to_audio_snapshot(&legacy_project)
            .keyframes_by_clip
            .get("c1")
            .and_then(|m| m.get("volume"))
            .cloned()
            .expect("legacy array track");

        let mut object_project = project_with_track_and_clip();
        object_project.keyframes_by_clip.insert(
            "c1".into(),
            json!({"volume": {
                "property": "volume",
                "keyframes": [
                    {"id":"k0","time":0,"value":0.5,"interpolation":"linear"},
                    {"id":"k1","time":500,"value":1.5,"interpolation":"ease-in"}
                ],
                "defaultValue": 0.0
            }}),
        );
        let canonical = project_to_audio_snapshot(&object_project)
            .keyframes_by_clip
            .get("c1")
            .and_then(|m| m.get("volume"))
            .cloned()
            .expect("canonical object track");

        assert_eq!(legacy.keyframes.len(), canonical.keyframes.len());
        for (a, b) in legacy.keyframes.iter().zip(canonical.keyframes.iter()) {
            assert_eq!(a.time, b.time);
            assert_eq!(a.value, b.value);
            assert_eq!(a.interpolation, b.interpolation);
        }
    }

    #[test]
    fn total_frames_matches_fps_and_duration() {
        // 30fps × 1s = 30 frames, 60fps × 1s = 60.
        assert_eq!(30, total_frames(30.0, 1000.0));
        assert_eq!(60, total_frames(60.0, 1000.0));
        // Duration 0 → defaults to DEFAULT_DURATION_MS (10_000ms) → 30×10=300.
        assert_eq!(300, total_frames(30.0, 0.0));
    }

    #[test]
    fn sequential_clip_sort_is_deterministic() {
        let p = project_with_track_and_clip();
        let snap = project_to_audio_snapshot(&p);
        let clip_types: Vec<&str> = snap.clips.iter().map(|c| c.clip_type.as_str()).collect();
        assert_eq!(vec!["audio"], clip_types);
    }

    #[test]
    fn test_audio_export_snapshot_preserves_new_effects_and_bypass() {
        let mut p = project_with_track_and_clip();
        let clip = p.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![
            AppliedEffect {
                id: "mb1".into(),
                kind: "multiband-compressor".into(),
                params: json!({"threshold1Db": -12.0, "ratio1": 4.0, "mix": 100.0}),
                enabled: true,
            },
            AppliedEffect {
                id: "sc1".into(),
                kind: "scientific-filter".into(),
                params: json!({"family": "chebyshev1", "cutoffHz": 3000.0, "order": 4}),
                enabled: false, // Bypassed
            },
            AppliedEffect {
                id: "g31".into(),
                kind: "graphic-eq".into(),
                params: json!({"b0": 2.5, "b17": 5.0, "masterGainDb": -1.0}),
                enabled: true,
            },
        ];
        clip.effect_ids = vec!["mb1".into(), "sc1".into(), "g31".into()];

        let snap = project_to_audio_snapshot(&p);
        let audio_clip = snap.clips.iter().find(|c| c.id == "c1").expect("c1");
        assert_eq!(3, audio_clip.applied_effects.len(), "All 3 effects must exist in export snapshot");

        // Verify order and enabled status preserved
        assert_eq!("mb1", audio_clip.applied_effects[0].id);
        assert_eq!("multiband-compressor", audio_clip.applied_effects[0].kind);
        assert!(audio_clip.applied_effects[0].enabled);
        assert_eq!(json!(-12.0), audio_clip.applied_effects[0].params["threshold1Db"]);

        assert_eq!("sc1", audio_clip.applied_effects[1].id);
        assert_eq!("scientific-filter", audio_clip.applied_effects[1].kind);
        assert!(!audio_clip.applied_effects[1].enabled, "Bypass status must be preserved");
        assert_eq!(json!("chebyshev1"), audio_clip.applied_effects[1].params["family"]);

        assert_eq!("g31", audio_clip.applied_effects[2].id);
        assert_eq!("graphic-eq", audio_clip.applied_effects[2].kind);
        assert!(audio_clip.applied_effects[2].enabled);
        assert_eq!(json!(2.5), audio_clip.applied_effects[2].params["b0"]);
        assert_eq!(json!(5.0), audio_clip.applied_effects[2].params["b17"]);
    }
}
