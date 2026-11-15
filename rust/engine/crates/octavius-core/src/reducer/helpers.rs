#![allow(non_snake_case)]

use crate::commands::EditorCommand;
use crate::model::{Clip, Project};
use serde_json::{Map, Value};

/// TS `clampPlayheadToContent` (engine-core.ts:654) — the single playhead
/// clamp authority. N5 transport reuses this; do not duplicate the rule.
pub fn clamp_playhead_to_content(project: &Project, time_ms: f64) -> f64 {
    let seq_duration = project
        .sequences
        .get(&project.root_sequence_id)
        .map(|s| s.duration)
        .unwrap_or(10_000.0);
    let mut natural_end: f64 = 0.0;
    let mut has_clips = false;
    for clip in project.clips.values() {
        has_clips = true;
        natural_end = natural_end.max(clip.display.to);
    }
    if !has_clips || natural_end == 0.0 {
        return time_ms.max(0.0);
    }
    time_ms.max(0.0).min(seq_duration.min(natural_end))
}

/// Cascade delete: remove the typed keyframe tracks (`keyframes_by_clip`)
/// belonging to the given clips. Called atomically at every candidate-project
/// deletion path so a published candidate never carries dangling track data.
pub fn cascade_keyframes_by_clip_delete(
    project: &mut Project,
    clip_ids: impl IntoIterator<Item = String>,
) {
    for id in clip_ids {
        project.keyframes_by_clip.remove(&id);
    }
}

/// Cascade delete: remove typed transition entries from `project.transitions`
/// whose endpoints intersect the deleted clip ids (outgoing or incoming).
pub fn cascade_transitions_delete(
    project: &mut Project,
    clip_ids: impl IntoIterator<Item = String>,
) {
    let doomed: std::collections::HashSet<String> = clip_ids.into_iter().collect();
    let dead: Vec<String> = project
        .transitions
        .values()
        .filter(|tr| {
            doomed.contains(&tr.outgoing_clip_id)
                || tr.incoming_clip_id.as_deref().is_some_and(|id| doomed.contains(id))
        })
        .map(|tr| tr.id.clone())
        .collect();
    for id in dead {
        project.transitions.remove(&id);
    }
}

/// Read the clip-local keyframe track for `property` (`keyframes_by_clip`).
/// Missing / malformed entries yield a fresh track seeded with the property
/// default, so an edit on an un-keyframed property still creates a real track.
pub(crate) fn read_keyframe_track(
    project: &Project,
    clip_id: &str,
    property: &str,
) -> crate::keyframes::KeyframeTrack {
    project
        .keyframes_by_clip
        .get(clip_id)
        .and_then(|entry| entry.get(property))
        .and_then(|v| crate::keyframes::KeyframeTrack::from_json(property, v))
        .unwrap_or_else(|| {
            crate::keyframes::KeyframeTrack::new(
                property,
                crate::keyframes::property_default(property),
            )
        })
}

/// Write a clip-local keyframe track back into `keyframes_by_clip[clip][prop]`.
pub(crate) fn write_keyframe_track(
    project: &mut Project,
    clip_id: &str,
    property: &str,
    track: &crate::keyframes::KeyframeTrack,
) {
    let entry = project
        .keyframes_by_clip
        .entry(clip_id.to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(Map::new());
    }
    if let Some(obj) = entry.as_object_mut() {
        obj.insert(property.to_string(), track.to_json());
    }
}

/// Element box for mask canonicalization: the clip's own `details.width/height`
/// when it paints a box (shape/text), else the root sequence canvas.
/// Returns `None` when the clip does not exist.
pub(crate) fn mask_element_size(project: &Project, clip_id: &str) -> Option<(f64, f64)> {
    let clip = project.clips.get(clip_id)?;
    let w = clip.details.get("width").and_then(Value::as_f64);
    let h = clip.details.get("height").and_then(Value::as_f64);
    if let (Some(w), Some(h)) = (w, h) {
        if w > 0.0 && h > 0.0 {
            return Some((w, h));
        }
    }
    let canvas = project
        .sequences
        .get(&project.root_sequence_id)
        .map(|s| s.canvas)
        .unwrap_or_default();
    Some((canvas.width as f64, canvas.height as f64))
}

/// TS rule: only SET_EXPORT_STATE, SET_SELECTION and SET_PLAYHEAD are explicitly
/// excluded by EngineStore.dispatch before the pre-mutation history push.
/// UNDO/REDO never push because the reducer returns the same state reference.
pub fn is_undoable(cmd: &EditorCommand) -> bool {
    !matches!(
        cmd,
        EditorCommand::SetSelection { .. }
            | EditorCommand::SetPlayhead { .. }
            | EditorCommand::SetExportState { .. }
            // Transport-mirror commands: the playback clock dispatches these
            // continuously (play/pause flips, drift re-anchors), so they must
            // not push native undo history, and — critically — must NOT bump
            // the Lock 3 revision. A bumped revision tells the desktop audio
            // driver (`ensureFreshBuffer` in native-audio-driver.ts) that the
            // project changed and the audible buffer must be re-rendered, which
            // destroys and re-creates the audio session at position 0 on EVERY
            // pause→resume. The video clock then got dragged back to 0 by the
            // audio-master drift correction. TS already skips history for
            // these dispatches; this keeps the native store at parity.
            | EditorCommand::SetPlaying { .. }
            | EditorCommand::SetPlaybackRate { .. }
            | EditorCommand::Undo
            | EditorCommand::Redo
    )
}

pub(crate) fn set_clip_detail(clip: &mut Clip, key: &str, value: Value) {
    if !clip.details.is_object() {
        clip.details = Value::Object(Map::new());
    }
    if let Some(obj) = clip.details.as_object_mut() {
        obj.insert(key.to_string(), value);
    }
}

pub(crate) fn merge_partial_object(
    target: &mut Map<String, Value>,
    key: &str,
    value: Option<Value>,
) {
    let Some(value) = value else { return };
    let mut current = target
        .get(key)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for (k, v) in value.as_object().cloned().unwrap_or_default() {
        current.insert(k, v);
    }
    target.insert(key.to_string(), Value::Object(current));
}

pub(crate) fn shallow_merge_value(target: &Value, source: &Value) -> Value {
    match (target, source) {
        (Value::Object(t), Value::Object(s)) => {
            let mut out = t.clone();
            for (k, v) in s {
                out.insert(k.clone(), v.clone());
            }
            Value::Object(out)
        }
        (_, v) => v.clone(),
    }
}

pub(crate) fn deep_merge_value(target: &Value, source: &Value) -> Value {
    if source.is_array() {
        return source.clone();
    }
    match (target, source) {
        (Value::Object(t), Value::Object(s)) => {
            let mut out = t.clone();
            for (k, v) in s {
                let merged = match out.get(k) {
                    Some(existing) => deep_merge_value(existing, v),
                    None => v.clone(),
                };
                out.insert(k.clone(), merged);
            }
            Value::Object(out)
        }
        (_, v) => v.clone(),
    }
}

pub(crate) fn refresh_sequence_duration(project: &mut Project) {
    let max_end = project
        .clips
        .values()
        .map(|c| c.display.to)
        .fold(0.0, f64::max);
    let root = project.root_sequence_id.clone();
    if let Some(seq) = project.sequences.get_mut(&root) {
        seq.duration = max_end;
    }
}

pub(crate) fn apply_layout_patch(project: &mut Project, patch: &serde_json::Value) {
    let ui = &mut project.ui;
    if let Some(s) = patch.get("activeMenuItem").and_then(|v| v.as_str()) {
        ui.active_menu_item = Some(s.to_string());
    }
    for (key, slot) in [
        ("showMenuItem", &mut ui.show_menu_item as *mut bool),
        ("showControlItem", &mut ui.show_control_item as *mut bool),
        ("showToolboxItem", &mut ui.show_toolbox_item as *mut bool),
        ("drawerOpen", &mut ui.drawer_open as *mut bool),
        (
            "controItemDrawerOpen",
            &mut ui.contro_item_drawer_open as *mut bool,
        ),
        ("showVideoScopes", &mut ui.show_video_scopes as *mut bool),
    ] {
        if let Some(v) = patch.get(key).and_then(|v| v.as_bool()) {
            unsafe {
                *slot = v;
            }
        }
    }
    if let Some(s) = patch.get("activeToolboxItem").and_then(|v| v.as_str()) {
        ui.active_toolbox_item = Some(s.to_string());
    }
    if let Some(s) = patch.get("floatingControl").and_then(|v| v.as_str()) {
        ui.floating_control = Some(s.to_string());
    }
    if let Some(v) = patch.get("typeControlItem").and_then(|v| v.as_str()) {
        ui.type_control_item = v.to_string();
    }
    if let Some(v) = patch.get("labelControlItem").and_then(|v| v.as_str()) {
        ui.label_control_item = v.to_string();
    }
    if let Some(v) = patch.get("workspace").and_then(|v| v.as_str()) {
        if v == "edit" || v == "color" || v == "audio" || v == "agenting" {
            ui.workspace = v.to_string();
        }
    }
}

pub(crate) fn target_id_different(current: &str, next: Option<&str>) -> bool {
    matches!(next, Some(id) if id != current)
}
