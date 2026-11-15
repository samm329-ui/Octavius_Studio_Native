//! N9 Color workspace application operations.
//!
//! Source authority: `panels/color-workspace/grading-bridge.ts` — Color
//! Workspace is an alternate UI over the existing Lumetri clip effect. This
//! module mirrors that contract: first control touch auto-applies `lumetri-color`
//! with generated defaults, edits use `UPDATE_EFFECT`, and reset uses the same
//! command. It does not create a second grading model or effect engine.

use crate::dispatch::Store;
use octavius_core::commands::{apply_effect, update_effect_params};
use octavius_core::lumetri;
use octavius_core::model::{Clip, Project};
use serde_json::Value;

pub fn selected_clip_id(project: &Project) -> Option<String> {
    project
        .ui
        .selection
        .iter()
        .find(|id| project.clips.contains_key(*id))
        .cloned()
}

pub fn effect_for(clip: &Clip) -> Option<&octavius_core::model::AppliedEffect> {
    clip.applied_effects
        .iter()
        .find(|e| e.kind == lumetri::LUMETRI_KIND || e.kind == lumetri::LEGACY_LUMETRI_KIND)
}

pub fn ensure_effect(store: &mut Store, clip_id: &str) -> Option<String> {
    let clip = store.project.clips.get(clip_id)?;
    if let Some(e) = effect_for(clip) {
        return Some(e.id.clone());
    }
    let effect_id = uuid::Uuid::new_v4().to_string();
    store.dispatch(apply_effect(
        clip_id,
        lumetri::LUMETRI_KIND,
        lumetri::defaults(),
        Some(effect_id.clone()),
    ));
    Some(effect_id)
}

pub fn current_params(store: &Store, clip_id: &str) -> Value {
    store
        .project
        .clips
        .get(clip_id)
        .and_then(effect_for)
        .map(|e| e.params.clone())
        .unwrap_or_else(lumetri::defaults)
}

pub fn update_path(store: &mut Store, clip_id: &str, path: &str, value: Value) -> bool {
    let Some(effect_id) = ensure_effect(store, clip_id) else {
        return false;
    };
    let translated = lumetri::translate_path(path);
    let current = current_params(store, clip_id);
    let merged = lumetri::apply_deep_set(&current, &translated, value);
    let clamped = lumetri::clamp_params(&merged);
    store.dispatch(update_effect_params(clip_id, &effect_id, clamped))
}

pub fn update_curve(
    store: &mut Store,
    clip_id: &str,
    curve: &str,
    points: Vec<(f64, f64)>,
) -> bool {
    let Some(effect_id) = ensure_effect(store, clip_id) else {
        return false;
    };
    let patch = if curve.starts_with("hueSatCurves.") {
        let channel = curve.trim_start_matches("hueSatCurves.");
        let (name, _) = channel.split_once(".points").unwrap_or((channel, ""));
        lumetri::hue_curve_patch(name, &points)
    } else {
        let channel = curve.trim_start_matches("rgbCurves.");
        let (name, _) = channel.split_once(".points").unwrap_or((channel, ""));
        lumetri::rgb_curve_patch(name, &points)
    };
    store.dispatch(update_effect_params(clip_id, &effect_id, patch))
}

pub fn reset_all(store: &mut Store, clip_id: &str) -> bool {
    let Some(effect) = store.project.clips.get(clip_id).and_then(effect_for) else {
        return false;
    };
    let effect_id = effect.id.clone();
    store.dispatch(update_effect_params(
        clip_id,
        &effect_id,
        lumetri::defaults(),
    ))
}

pub fn reset_module(store: &mut Store, clip_id: &str, module: &str) -> bool {
    let Some(effect) = store.project.clips.get(clip_id).and_then(effect_for) else {
        return false;
    };
    let effect_id = effect.id.clone();
    let Some(patch) = lumetri::module_reset_patch(module) else {
        return false;
    };
    store.dispatch(update_effect_params(clip_id, &effect_id, patch))
}

#[cfg(test)]
mod tests {
    use super::*;
    use octavius_core::commands::add_clip;
    use octavius_core::model::TimeRange;
    use serde_json::json;

    fn project_with_clip() -> Store {
        let mut s = Store::new("n9");
        s.project.tracks.insert(
            "v1".into(),
            octavius_core::model::Track {
                id: "v1".into(),
                track_type: octavius_core::model::TrackType::Video,
                group: octavius_core::model::TrackGroup::Video,
                name: "V1".into(),
                order: 0,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec![],
                paired_track_id: None, format: None,
            solo: false,
            applied_effects: vec![],
            },
        );
        s.dispatch(add_clip(
            Clip {
                id: "c1".into(),
                clip_type: octavius_core::model::ClipType::ColorMatte,
                track_id: "v1".into(),
                asset_id: None,
                name: "c1".into(),
                display: TimeRange {
                    from: 0.0,
                    to: 1000.0,
                },
                trim: TimeRange {
                    from: 0.0,
                    to: 1000.0,
                },
                transform: Default::default(),
                details: json!({"color":"#808080"}),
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
        s
    }

    #[test]
    fn first_update_creates_lumetri_and_nested_path_is_canonical() {
        let mut s = project_with_clip();
        assert!(update_path(&mut s, "c1", "light.exposure", json!(2.0)));
        let params = current_params(&s, "c1");
        assert_eq!(
            params["basicCorrection"]["light"]["exposure"].as_f64(),
            Some(2.0)
        );
        assert_eq!(
            params["basicCorrection"]["whiteBalance"]["saturation"].as_f64(),
            Some(100.0)
        );
    }

    #[test]
    fn reset_path_and_module_use_the_same_effect_authority() {
        let mut s = project_with_clip();
        assert!(update_path(&mut s, "c1", "light.exposure", json!(3.0)));
        reset_module(&mut s, "c1", "basicCorrection");
        let params = current_params(&s, "c1");
        assert_eq!(params["basicCorrection"]["light"]["exposure"], json!(0));
        assert!(params.get("creative").is_some());
    }

    #[test]
    fn curve_patch_replaces_points_but_keeps_channels() {
        let mut s = project_with_clip();
        assert!(update_path(&mut s, "c1", "light.contrast", json!(1.0)));
        assert!(update_curve(
            &mut s,
            "c1",
            "rgbCurves.master",
            vec![(64.0, 32.0), (192.0, 224.0)]
        ));
        let params = current_params(&s, "c1");
        assert_eq!(
            params["curves"]["rgbCurves"]["master"]["points"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            params["curves"]["rgbCurves"]["red"]["points"]
                .as_array()
                .unwrap()
                .len(),
            0
        );
    }
}
