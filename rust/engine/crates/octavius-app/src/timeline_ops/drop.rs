use super::*;
use crate::dispatch::Store;
use octavius_core::commands::{add_clip, add_track, set_playhead};
use octavius_core::model::{Clip, ClipType, TimeRange, Track, TrackGroup, TrackType};
use octavius_core::selectors::select_track_clips;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// External media drop (`store/upload-store.ts` `addFileToTimeline`)
//
// The web UI's media-drop path is a multi-step gesture: optional first-video
// project settings, target resolution (explicit lane → lowest-end lane →
// new lane), gap-fitted placement, clip insertion, sequence-duration
// extension, selection, and a playhead reveal. On the native path that whole
// gesture must be ONE undo entry, so this module owns the sequence and wraps
// it in `begin_batch` / `end_batch` — the same primitive TS uses for
// `addVideoWithAudioExtraction`'s group gesture.
//
// Everything below dispatches through [`Store::dispatch`]; no reducer logic is
// duplicated here (ledger I.1).
// ---------------------------------------------------------------------------

/// File-type → track group, TS `FILE_TYPE_TO_TRACK_GROUP`
/// (`upload-store.ts:110`). Unknown types default to `video`, exactly like
/// the TS `|| "video"` fallback.
pub fn file_type_track_group(file_type: &str) -> TrackGroup {
    match file_type {
        "audio" => TrackGroup::Audio,
        "text" => TrackGroup::Text,
        "caption" => TrackGroup::Subtitle,
        // video / image / adjustment / colormatte / overlay / shape /
        // transition / unknown → video.
        _ => TrackGroup::Video,
    }
}

/// TS `validateFileTypeForTrack` (`upload-store.ts:134`). Returns the
/// user-facing error message, or `None` when the drop is legal.
pub fn validate_file_type_for_track(file_type: &str, track_group: TrackGroup) -> Option<String> {
    let required = file_type_track_group(file_type);
    if required == track_group {
        return None;
    }
    let label = |g: TrackGroup, for_media: bool| match (g, for_media) {
        (TrackGroup::Video, true) => "Video/Image",
        (TrackGroup::Video, false) => "Video",
        (TrackGroup::Audio, _) => "Audio",
        (TrackGroup::Text, true) => "Text",
        (TrackGroup::Text, false) => "Text",
        (TrackGroup::Subtitle, true) => "Caption",
        (TrackGroup::Subtitle, false) => "Subtitle",
    };
    Some(format!(
        "{} clips cannot be moved to {} tracks",
        label(required, true),
        label(track_group, false)
    ))
}

/// `Track.group` with the TS reduction chain
/// (`targetTrack.group || (type === "audio" ? "audio" : type === "caption" ?
/// "subtitle" : type === "text" ? "text" : "video")`) applied.
///
/// `Track.group` carries `#[serde(default)]` in Rust, so a legacy track saved
/// without a `group` key deserializes to `Video` rather than being absent —
/// the TS `||` chain exists to catch exactly that case, and here the same
/// recovery comes from the track's `type` instead.
pub fn track_group_with_fallback(track: &Track) -> TrackGroup {
    match track.track_type {
        TrackType::Audio if track.group == TrackGroup::Video => TrackGroup::Audio,
        TrackType::Text if track.group == TrackGroup::Video => TrackGroup::Text,
        TrackType::Caption if track.group == TrackGroup::Video => TrackGroup::Subtitle,
        _ => track.group.clone(),
    }
}

/// TS `prefix` for auto-created lanes (`upload-store.ts:391`).
fn lane_prefix(group: &TrackGroup) -> &'static str {
    match group {
        TrackGroup::Video => "V",
        TrackGroup::Audio => "A",
        TrackGroup::Text => "T",
        TrackGroup::Subtitle => "S",
    }
}

/// The intent of one external media drop, as the UI understands it at drop
/// time. `target_track_id` is the lane the pointer landed on (or the freshly
/// committed preview lane); `None` means "pick a lane for me".
///
/// Deserialized straight off the IPC boundary (`octavius_drop_media`), so the
/// field names are the camelCase keys the UI sends.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DropIntent {
    /// Drag payload id — becomes the clip's `assetId`, matching TS
    /// `mockUpload.id` reaching `assetId: upload.id`.
    pub asset_id: String,
    /// Display name (`upload.fileName`).
    pub name: String,
    /// Editor file type: `video` / `image` / `audio` / `adjustment` /
    /// `colormatte`. Drives clip type, lane type and validation.
    pub file_type: String,
    /// Playable source (`details.src`).
    pub src: String,
    /// Source duration in ms (TS `durationSec * 1000`).
    pub duration_ms: f64,
    #[serde(default)]
    pub source_in_ms: Option<f64>,
    #[serde(default)]
    pub source_out_ms: Option<f64>,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
    #[serde(default)]
    pub fps: f64,
    /// Resolved drop position; `None` appends to the lane end.
    #[serde(default)]
    pub drop_time_ms: Option<f64>,
    /// Lane the pointer landed on, when any.
    #[serde(default)]
    pub target_track_id: Option<String>,
    /// Colour for a `colormatte` drop (`details.color`).
    #[serde(default)]
    pub color: Option<String>,
}

impl DropIntent {
    /// Clip type derived from `file_type`, TS `upload-store.ts:271`.
    fn clip_type(&self) -> ClipType {
        match self.file_type.as_str() {
            "audio" => ClipType::Audio,
            "image" => ClipType::Image,
            "adjustment" => ClipType::Adjustment,
            "colormatte" => ClipType::ColorMatte,
            _ => ClipType::Video,
        }
    }

    /// Track type for an auto-created lane, TS `upload-store.ts:280`.
    fn track_type(&self) -> TrackType {
        match file_type_track_group(&self.file_type) {
            TrackGroup::Audio => TrackType::Audio,
            TrackGroup::Text => TrackType::Text,
            TrackGroup::Subtitle => TrackType::Caption,
            TrackGroup::Video => TrackType::Video,
        }
    }
}

/// Outcome of one external drop. `error` carries the TS validation message
/// verbatim so the UI's existing `setDropError` path is unchanged.
#[derive(Debug, Clone, PartialEq)]
pub struct DropOutcome {
    pub success: bool,
    pub error: Option<String>,
    pub clip_id: Option<String>,
    pub track_id: Option<String>,
    /// True when this drop materialised a NEW lane (so a caller that had
    /// created a preview lane knows the drop owned it).
    pub created_track: bool,
}

impl DropOutcome {
    fn failed(error: impl Into<String>) -> Self {
        Self {
            success: false,
            error: Some(error.into()),
            clip_id: None,
            track_id: None,
            created_track: false,
        }
    }
}

/// TS `sanitizePositiveFiniteDuration` (`upload-store.ts:152`): non-finite or
/// non-positive → 5 (seconds in TS, so 5000 ms here).
fn sanitize_duration_ms(raw: f64) -> f64 {
    if raw.is_finite() && raw > 0.0 {
        raw
    } else {
        5000.0
    }
}

fn sanitize_source_range(
    total_duration_ms: f64,
    source_in_ms: Option<f64>,
    source_out_ms: Option<f64>,
) -> (f64, f64) {
    let source_in = source_in_ms
        .filter(|value| value.is_finite())
        .map(|value| value.clamp(0.0, total_duration_ms))
        .unwrap_or(0.0);
    let source_out = source_out_ms
        .filter(|value| value.is_finite())
        .map(|value| value.clamp(source_in, total_duration_ms))
        .unwrap_or(total_duration_ms);
    if source_in_ms == Some(0.0) && source_out_ms == Some(0.0) {
        return (0.0, total_duration_ms);
    }
    (source_in, source_out)
}

/// TS `upload.width || 1920` style fallback. Rust has no `undefined`, so an
/// omitted IPC field arrives as `0.0` — and `0` is falsy in TS too, so both
/// "absent" and "zero" must take the fallback. A non-finite value takes it as
/// well, matching the JS `||` on `NaN`.
fn sanitize_dimension(raw: f64, fallback: f64) -> f64 {
    if raw.is_finite() && raw > 0.0 {
        raw
    } else {
        fallback
    }
}

/// Largest finite `display.to` on a lane, TS `Math.max(...finiteEnds)`
/// with its `finiteEnds.length > 0 ? … : 0` guard.
fn lane_end_ms(project: &octavius_core::model::Project, track_id: &str) -> Option<f64> {
    let ends: Vec<f64> = project
        .clips
        .values()
        .filter(|c| c.track_id == track_id)
        .map(|c| c.display.to)
        .filter(|v| v.is_finite())
        .collect();
    if ends.is_empty() {
        None
    } else {
        Some(ends.iter().fold(f64::NEG_INFINITY, |a, b| a.max(*b)))
    }
}

/// TS gap-fit (`upload-store.ts:325`): the first gap that can host the whole
/// clip at `drop_time_ms`, else after-last / before-first / append fallbacks.
/// Clips arrive start-sorted from [`select_track_clips`].
fn gap_fitted_start(clips: &[&Clip], drop_time_ms: f64, duration_ms: f64) -> f64 {
    for (i, clip) in clips.iter().enumerate() {
        let gap_start = if i == 0 { 0.0 } else { clips[i - 1].display.to };
        let gap_end = clip.display.from;
        if drop_time_ms >= gap_start && drop_time_ms + duration_ms <= gap_end {
            return drop_time_ms;
        }
    }
    match (clips.first(), clips.last()) {
        (Some(first), Some(last)) => {
            if drop_time_ms >= last.display.to {
                drop_time_ms
            } else if drop_time_ms < first.display.from {
                drop_time_ms
            } else {
                last.display.to
            }
        }
        // TS `lastClip` undefined ⇒ `startMs = lastClip ? … : 0`.
        _ => 0.0,
    }
}

/// The lane that should receive a drop with no explicit target:
/// TS "empty lane, else the lane with the lowest end time"
/// (`upload-store.ts:395`). Returns `None` when the group has no lanes yet.
fn best_lane_for_group(
    project: &octavius_core::model::Project,
    group: &TrackGroup,
) -> Option<String> {
    // TS `selectTracksByGroup` order = ordered tracks filtered by group.
    let candidates: Vec<String> = ordered_track_ids(project)
        .into_iter()
        .filter(|id| track_group_with_fallback(&project.tracks[id]) == *group)
        .collect();
    if candidates.is_empty() {
        return None;
    }
    // `bestTrack = existingTracks[0]`, `maxEndMs = 0`; a lane only displaces
    // the incumbent when its end is strictly greater, so an all-empty group
    // keeps the first lane — and an empty incumbent is replaced by the first
    // lane that has any content.
    let mut best = candidates[0].clone();
    let mut max_end = 0.0_f64;
    for id in &candidates {
        match lane_end_ms(project, id) {
            Some(end) if end > max_end => {
                max_end = end;
                best = id.clone();
            }
            None if max_end == 0.0 => {
                best = id.clone();
            }
            _ => {}
        }
    }
    Some(best)
}

/// Build the `Clip` for a drop, mirroring `upload-store.ts:444`.
fn make_drop_clip(
    clip_id: &str,
    track_id: &str,
    intent: &DropIntent,
    start_ms: f64,
    duration_ms: f64,
    source_in_ms: f64,
    source_out_ms: f64,
    source_duration_ms: f64,
) -> Clip {
    let mut details = serde_json::json!({
        "src": intent.src,
        "width": intent.width,
        "height": intent.height,
        "name": intent.name,
        "volume": 100,
        "playbackRate": 1,
    });
    // TS spreads `audioSourceType` only for audio and `color` only for
    // colormatte, so neither key may appear on other clip types.
    if let Some(obj) = details.as_object_mut() {
        if intent.file_type == "audio" {
            obj.insert(
                "audioSourceType".to_string(),
                serde_json::json!("standalone"),
            );
        }
        if intent.file_type == "colormatte" {
            if let Some(color) = &intent.color {
                obj.insert("color".to_string(), serde_json::json!(color));
            }
        }
    }

    let mut metadata = serde_json::json!({
        "duration": source_duration_ms / 1000.0,
        "width": intent.width,
        "height": intent.height,
        "fps": intent.fps,
    });
    // TS `previewUrl` is `undefined` for non-video, and `JSON.stringify`
    // drops it — so the key must be absent, not null.
    if intent.file_type == "video" {
        if let Some(obj) = metadata.as_object_mut() {
            obj.insert("previewUrl".to_string(), serde_json::json!(intent.src));
        }
    }

    Clip {
        id: clip_id.to_string(),
        clip_type: intent.clip_type(),
        track_id: track_id.to_string(),
        asset_id: Some(intent.asset_id.clone()),
        name: intent.name.clone(),
        display: TimeRange {
            from: start_ms,
            to: start_ms + duration_ms,
        },
        trim: TimeRange {
            from: source_in_ms,
            to: source_out_ms,
        },
        transform: octavius_core::model::Transform::default(),
        details,
        applied_effects: vec![],
        effect_ids: vec![],
        keyframe_ids: vec![],
        metadata: Some(metadata),
        link_group_id: None,
        is_rotoscope_subject: false,
        rotoscope_source_track_id: None,
        rotoscope_matte_set_id: None,
        rotoscope_matte_version: None,
        rotoscope_matte_quality: None,
        label: None,
        is_merged: false,
        merged_clip_data: None,
        source_fps: Some(intent.fps),
        source_duration: Some(source_duration_ms / 1000.0),
        insertion_in: Some(source_in_ms),
        insertion_out: Some(source_out_ms),
    }
}

/// Commit one external media drop — the native half of the web UI's
/// `addFileToTimeline` (`store/upload-store.ts:211`).
///
/// The whole gesture lands as ONE undo entry: optional first-video project
/// settings, lane resolution/creation, clip insertion, sequence-duration
/// extension, selection, and the playhead reveal are all reduced inside a
/// single `begin_batch` / `end_batch` pair. A rejected drop (type/lane
/// mismatch, missing lane, non-finite timings) changes nothing and returns
/// the TS message in [`DropOutcome::error`].
///
/// The caller is responsible for the pieces the UI already owns: resolving a
/// playable source, registering the drag payload as an upload, and (for a
/// video drop) the audio-extraction gesture that wraps this call.
pub fn commit_external_drop(store: &mut Store, intent: &DropIntent) -> DropOutcome {
    let source_duration_ms = sanitize_duration_ms(intent.duration_ms);
    let (source_in_ms, source_out_ms) = sanitize_source_range(
        source_duration_ms,
        intent.source_in_ms,
        intent.source_out_ms,
    );
    let duration_ms = source_out_ms - source_in_ms;
    if !duration_ms.is_finite() || duration_ms <= 0.0 {
        return DropOutcome::failed("Invalid source In/Out range — please re-import the media.");
    }

    // ── Target resolution happens BEFORE the batch: a rejection must not
    // create a history entry, and TS returns before any dispatch too. ──
    let group = file_type_track_group(&intent.file_type);

    let explicit_target = match &intent.target_track_id {
        Some(id) => match store.project.tracks.get(id) {
            Some(_) => Some(id.clone()),
            // TS `targetTrack not found` → the drop fails outright.
            None => return DropOutcome::failed("Target track not found"),
        },
        None => None,
    };

    if let Some(id) = &explicit_target {
        let track = &store.project.tracks[id];
        if let Some(error) =
            validate_file_type_for_track(&intent.file_type, track_group_with_fallback(track))
        {
            return DropOutcome::failed(error);
        }
    }

    let target = explicit_target
        .clone()
        .or_else(|| best_lane_for_group(&store.project, &group));

    // ── Placement math (read-only) ──
    let (start_ms, created_track) = match &target {
        Some(id) => {
            let clips = select_track_clips(&store.project, id);
            let start = match intent.drop_time_ms {
                Some(drop) if !clips.is_empty() => gap_fitted_start(&clips, drop, duration_ms),
                Some(drop) => drop,
                None => lane_end_ms(&store.project, id).unwrap_or(0.0),
            };
            (start, false)
        }
        None => (0.0, true),
    };

    if !start_ms.is_finite() {
        return DropOutcome::failed("Invalid clip timing — please re-import the media.");
    }
    let final_from = start_ms;
    let final_to = start_ms + duration_ms;
    if !final_from.is_finite() || !final_to.is_finite() || final_to <= final_from {
        return DropOutcome::failed("Invalid clip timing — please re-import the media.");
    }

    let clip_id = uuid::Uuid::new_v4().to_string();

    // ── The gesture: one undo entry for everything below ──
    store.begin_batch();

    let track_id = match &target {
        Some(id) => id.clone(),
        None => {
            // TS auto-lane naming: `{prefix}{existingInGroup + 1}` with
            // `order = existingInGroup` (`upload-store.ts:414`).
            let existing: Vec<String> = ordered_track_ids(&store.project)
                .into_iter()
                .filter(|id| track_group_with_fallback(&store.project.tracks[id]) == group)
                .collect();
            let name = format!("{}{}", lane_prefix(&group), existing.len() + 1);
            let id = uuid::Uuid::new_v4().to_string();
            store.dispatch(add_track(Track {
                id: id.clone(),
                track_type: intent.track_type(),
                group: group.clone(),
                name,
                order: existing.len() as i32,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec![],
                paired_track_id: None, format: None,
            solo: false,
            applied_effects: vec![],
            }));
            id
        }
    };

    let clip = make_drop_clip(
        &clip_id,
        &track_id,
        intent,
        final_from,
        duration_ms,
        source_in_ms,
        source_out_ms,
        source_duration_ms,
    );
    store.dispatch(add_clip(clip, Some(track_id.clone())));

    // First video on an empty timeline adopts the project's canvas + fps
    // (TS `upload-store.ts:258`). Checked against the pre-insert count so a
    // clip that was just added cannot make the timeline "non-empty" for its
    // own drop.
    if store.project.clips.len() == 1 && intent.file_type == "video" {
        let width = sanitize_dimension(intent.width, 1920.0);
        let height = sanitize_dimension(intent.height, 1080.0);
        let fps = sanitize_dimension(intent.fps, 30.0);
        if width > 0.0 && height > 0.0 {
            store.dispatch(octavius_core::commands::set_canvas(
                width as u32,
                height as u32,
            ));
        }
        if fps > 0.0 {
            store.dispatch(octavius_core::commands::set_fps(fps));
        }
    }

    // Extend the root sequence when the clip exceeds the current bounds
    // (`upload-store.ts:493`, which passes `skipHistory`).
    //
    // There is no native command for this: `EditorCommand::LoadProject` is a
    // deliberate no-op in the reducer ("full replace handled by loader",
    // reducer.rs:71) and the only writer of `seq.duration` is
    // `refresh_sequence_duration`, which runs on clip DELETE and *clamps* the
    // bound to the max clip end. So a grow-only extension is a store-level
    // post-step, exactly like the loader the TS skipHistory path stands in
    // for — and because the whole drop is inside the open batch, it is still
    // captured by the single undo entry.
    let root_id = store.project.root_sequence_id.clone();
    if let Some(seq) = store.project.sequences.get_mut(&root_id) {
        if final_to > seq.duration {
            seq.duration = final_to;
        }
    }

    // `select_clip` is a gesture helper that itself dispatches, so it must not
    // be wrapped in `dispatch`. The reveal is a plain SET_PLAYHEAD.
    select_clip(store, &clip_id, false);
    store.dispatch(set_playhead(final_from));
    store.end_batch();

    DropOutcome {
        success: true,
        error: None,
        clip_id: Some(clip_id),
        track_id: Some(track_id),
        created_track,
    }
}
