//! Quick adjustments own a specific instance in the ordinary effect stack.
use crate::model::{AppliedEffect, Project};
use serde_json::json;

fn adjustment_definition(key: &str) -> Option<(&'static str, &'static str, f64, f64)> {
    Some(match key {
        "blur" => ("blur", "radius", 0.0, 100.0),
        "brightness" => ("brightness", "brightness", 100.0, 200.0),
        "contrast" => ("contrast", "contrast", 100.0, 200.0),
        "saturation" => ("saturate", "saturation", 100.0, 200.0),
        _ => return None,
    })
}

/// Keep the legacy display fields consistent with edits to owned instances.
pub(crate) fn sync_legacy_adjustment(clip: &mut crate::model::Clip, id: &str, removed: bool) {
    let Some(effect) = clip.applied_effects.iter().find(|e| e.id == id) else {
        return;
    };
    for key in ["blur", "brightness", "contrast", "saturation"] {
        let (kind, param, default, _) = adjustment_definition(key).unwrap();
        if effect.kind != kind || !id.starts_with(&format!("{kind}_")) {
            continue;
        }
        let value = if removed {
            Some(default)
        } else {
            effect.params.get(param).and_then(|v| v.as_f64())
        };
        if let Some(value) = value {
            if !clip.details.is_object() {
                clip.details = json!({});
            }
            clip.details[key] = json!(value);
        }
    }
}

/// Stage parameter and animation changes together before publishing either.
pub fn update_effect_at(
    project: &mut Project,
    clip_id: &str,
    effect_id: &str,
    params: &serde_json::Value,
    edits: &[crate::commands::EffectKeyframeEdit],
) -> bool {
    use crate::commands::EditorCommand;
    use crate::reducer::{helpers, keyframes, locks};
    let Some(effect) = project
        .clips
        .get(clip_id)
        .and_then(|c| c.applied_effects.iter().find(|e| e.id == effect_id))
    else {
        return false;
    };
    if crate::effects::validate_param_patch(&effect.kind, params).is_err() {
        return false;
    }
    let merged = helpers::deep_merge_value(&effect.params, params);
    let mut staged = Vec::new();
    let mut targets = std::collections::HashSet::new();
    for edit in edits {
        let prefix = format!("effect.{effect_id}.");
        if !edit.property.starts_with(&prefix)
            || !edit.time_ms.is_finite()
            || edit.time_ms < 0.0
            || !targets.insert((edit.clip_id.clone(), edit.property.clone()))
        {
            return false;
        }
        let guard = EditorCommand::SetKeyframeTrack {
            clipId: edit.clip_id.clone(),
            property: edit.property.clone(),
            track: json!({}),
        };
        if locks::locked_content_target(project, &guard).is_some() {
            return false;
        }
        if project
            .keyframes_by_clip
            .get(&edit.clip_id)
            .and_then(|v| v.get(&edit.property))
            .is_some_and(|v| {
                crate::keyframes::KeyframeTrack::from_json(&edit.property, v).is_none()
            })
        {
            return false;
        }
        let track = helpers::read_keyframe_track(project, &edit.clip_id, &edit.property);
        let next =
            crate::keyframes::add_keyframe(track, edit.time_ms, edit.value.clone(), "linear");
        if !keyframes::valid_authored_track(project, &edit.clip_id, &edit.property, &next.to_json())
        {
            return false;
        }
        staged.push((edit.clip_id.clone(), edit.property.clone(), next));
    }
    let effect = project
        .clips
        .get_mut(clip_id)
        .unwrap()
        .applied_effects
        .iter_mut()
        .find(|e| e.id == effect_id)
        .unwrap();
    effect.params = merged;
    sync_legacy_adjustment(project.clips.get_mut(clip_id).unwrap(), effect_id, false);
    for (id, property, track) in staged {
        helpers::write_keyframe_track(project, &id, &property, &track);
    }
    true
}

pub fn set_adjustment(project: &mut Project, clip_id: &str, key: &str, value: f64) -> bool {
    let Some((kind, parameter, default, max)) = adjustment_definition(key) else {
        return false;
    };
    if !value.is_finite() || value < 0.0 || value > max {
        return false;
    }
    let Some(clip) = project.clips.get_mut(clip_id) else {
        return false;
    };
    let prefix = format!("{kind}_");
    let owned = clip
        .applied_effects
        .iter()
        .position(|e| e.kind == kind && e.id.starts_with(&prefix));
    if let Some(index) = owned {
        let id = &clip.applied_effects[index].id;
        let animated = project
            .keyframes_by_clip
            .get(clip_id)
            .and_then(|v| v.as_object())
            .is_some_and(|tracks| {
                tracks
                    .keys()
                    .any(|p| p.starts_with(&format!("effect.{id}.")))
            });
        if value == default && !animated {
            clip.applied_effects.remove(index);
        } else {
            let effect = &mut clip.applied_effects[index];
            if !effect.params.is_object() {
                effect.params = json!({});
            }
            effect.params[parameter] = json!(value);
        }
    } else if value != default {
        clip.applied_effects.push(AppliedEffect {
            id: format!("{prefix}{}", uuid::Uuid::new_v4()),
            kind: kind.into(),
            params: json!({(parameter): value}),
            enabled: true,
        });
    }
    // Retain the legacy display value until old projects and preview callers
    // have migrated. The owned instance supplies the processing parameters.
    if !clip.details.is_object() {
        clip.details = json!({});
    }
    clip.details[key] = json!(value);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::create_empty_project;

    #[test]
    fn animated_update_is_atomic() {
        use crate::commands::EffectKeyframeEdit;
        let mut project = create_empty_project("test");
        let mut clip = crate::reducer::text::make_text_clip("t", 0.0, false);
        clip.id = "c".into();
        clip.applied_effects.push(AppliedEffect {
            id: "e".into(),
            kind: "brightness".into(),
            params: json!({"brightness":100}),
            enabled: true,
        });
        project.clips.insert("c".into(), clip);
        let before = project.clone();
        let edit = |value| EffectKeyframeEdit {
            clip_id: "c".into(),
            property: "effect.e.brightness".into(),
            time_ms: 100.0,
            value,
        };
        assert!(!update_effect_at(
            &mut project,
            "c",
            "e",
            &json!({"brightness":150}),
            &[edit(json!("invalid"))]
        ));
        assert_eq!(project, before);
        assert!(update_effect_at(
            &mut project,
            "c",
            "e",
            &json!({"brightness":150}),
            &[edit(json!(150))]
        ));
        assert_eq!(
            project.clips["c"].applied_effects[0].params["brightness"],
            150
        );
        assert_eq!(
            project.keyframes_by_clip["c"]["effect.e.brightness"]["keyframes"][0]["value"],
            150
        );
    }

    #[test]
    fn quick_adjustments_preserve_generic_instances() {
        let mut project = create_empty_project("test");
        let mut clip = crate::reducer::text::make_text_clip("t", 0.0, false);
        clip.id = "c".into();
        clip.applied_effects.push(AppliedEffect {
            id: "generic".into(),
            kind: "brightness".into(),
            params: json!({"brightness": 140}),
            enabled: true,
        });
        project.clips.insert("c".into(), clip);
        assert!(set_adjustment(&mut project, "c", "brightness", 120.0));
        let id = project.clips["c"].applied_effects[1].id.clone();
        assert!(set_adjustment(&mut project, "c", "brightness", 130.0));
        assert_eq!(project.clips["c"].applied_effects[1].id, id);
        assert!(!set_adjustment(&mut project, "c", "brightness", 201.0));
        assert!(set_adjustment(&mut project, "c", "brightness", 100.0));
        assert_eq!(project.clips["c"].applied_effects.len(), 1);
        assert_eq!(
            project.clips["c"].applied_effects[0].params["brightness"],
            140
        );
    }
}
