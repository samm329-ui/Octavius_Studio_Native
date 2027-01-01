//! Native caption regrouping. Font metrics are supplied by the presentation layer.
use crate::model::{ClipType, Project, TimeRange};
use serde_json::{json, Value};
use std::collections::HashSet;

pub fn regroup(
    project: &mut Project,
    ids: &[String],
    mode: &str,
    lines: Option<usize>,
    widths: Option<&[f64]>,
    space: Option<f64>,
    max_width: Option<f64>,
) -> bool {
    if ids.is_empty() || ids.iter().collect::<HashSet<_>>().len() != ids.len() {
        return false;
    }
    let Some(base) = project.clips.get(&ids[0]).cloned() else {
        return false;
    };
    if !project.tracks.contains_key(&base.track_id) {
        return false;
    }
    let mut words = Vec::<Value>::new();
    for id in ids {
        let Some(clip) = project.clips.get(id) else {
            return false;
        };
        if clip.clip_type != ClipType::Caption
            || clip.track_id != base.track_id
            || clip.link_group_id.is_some()
        {
            return false;
        }
        let Some(items) = clip.details.get("words").and_then(Value::as_array) else {
            return false;
        };
        for word in items {
            let (Some(_), Some(start), Some(end)) = (
                word.get("word").and_then(Value::as_str),
                word.get("start").and_then(Value::as_f64),
                word.get("end").and_then(Value::as_f64),
            ) else {
                return false;
            };
            if !start.is_finite() || !end.is_finite() || start < 0.0 || end < start {
                return false;
            }
            words.push(word.clone());
        }
    }
    if words.is_empty() {
        return false;
    }
    let mut groups: Vec<(Vec<Value>, Vec<usize>)> = Vec::new();
    match mode {
        "linesPerCaption" => {
            let (Some(n), Some(widths), Some(space), Some(max)) = (lines, widths, space, max_width)
            else {
                return false;
            };
            if n == 0
                || widths.len() != words.len()
                || !space.is_finite()
                || space < 0.0
                || !max.is_finite()
                || max <= 0.0
                || widths.iter().any(|w| !w.is_finite() || *w < 0.0)
            {
                return false;
            }
            let mut group = Vec::new();
            let mut breaks = Vec::new();
            let mut line_width = 0.0;
            for (word, width) in words.into_iter().zip(widths.iter().copied()) {
                if !group.is_empty() && line_width + space + width > max {
                    if breaks.len() + 1 >= n {
                        groups.push((std::mem::take(&mut group), std::mem::take(&mut breaks)));
                    } else {
                        breaks.push(group.len());
                    }
                    line_width = 0.0;
                }
                line_width += if line_width > 0.0 {
                    space + width
                } else {
                    width
                };
                group.push(word);
            }
            if !group.is_empty() {
                groups.push((group, breaks));
            }
        }
        "singleWord" => {
            for word in words {
                groups.push((vec![word], vec![]));
            }
        }
        "punctuationOrPause" | "time" => {
            let mut group = Vec::new();
            let first = words[0]["start"].as_f64().unwrap();
            let mut interval_start = first;
            for i in 0..words.len() {
                let word = &words[i];
                let start = word["start"].as_f64().unwrap();
                if mode == "time" && !group.is_empty() && start >= interval_start + 500.0 {
                    groups.push((std::mem::take(&mut group), vec![]));
                }
                if mode == "time" && start >= interval_start + 500.0 {
                    interval_start = first + ((start - first) / 500.0).floor() * 500.0;
                }
                group.push(word.clone());
                if mode == "punctuationOrPause" {
                    let punctuation = word["word"]
                        .as_str()
                        .unwrap()
                        .chars()
                        .any(|c| ".,!?;".contains(c));
                    let pause = words.get(i + 1).is_some_and(|next| {
                        next["start"].as_f64().unwrap() - word["end"].as_f64().unwrap() >= 150.0
                    });
                    if punctuation || pause {
                        groups.push((std::mem::take(&mut group), vec![]));
                    }
                }
            }
            if !group.is_empty() {
                groups.push((group, vec![]));
            }
        }
        _ => return false,
    }
    // Transition endpoints anchor clip entrances and exits. Keep those edges
    // as boundaries even when a requested caption group spans them.
    let originals: Vec<_> = ids.iter().map(|id| project.clips[id].clone()).collect();
    // A change in styling or automation must retain its source boundary.
    // Identical unanimated captions can still be regrouped across clip edges.
    let signature = |clip: &crate::model::Clip| {
        let mut c = clip.clone();
        c.id.clear();
        c.display = TimeRange::default();
        c.trim = TimeRange::default();
        c.keyframe_ids.clear();
        if let Some(details) = c.details.as_object_mut() {
            for field in [
                "text",
                "words",
                "lineBreaks",
                "linesPerCaption",
                "wordsPerLine",
            ] {
                details.remove(field);
            }
        }
        c
    };
    let base_signature = signature(&base);
    let preserve_edges = |c: &crate::model::Clip| {
        project.keyframes_by_clip.contains_key(&c.id) || signature(c) != base_signature
    };
    let mut anchors = Vec::<f64>::new();
    for old in &originals {
        if preserve_edges(old) {
            anchors.extend([old.display.from, old.display.to]);
        }
    }
    for transition in project.transitions.values() {
        if let Some(clip) = originals
            .iter()
            .find(|c| c.id == transition.outgoing_clip_id)
        {
            let role = super::transition_retarget::endpoint_role(transition.placement, false);
            anchors.push(if role == super::TransitionRole::Entrance {
                clip.display.from
            } else {
                clip.display.to
            });
        }
        if let Some(clip) = originals
            .iter()
            .find(|c| Some(&c.id) == transition.incoming_clip_id.as_ref())
        {
            let role = super::transition_retarget::endpoint_role(transition.placement, true);
            anchors.push(if role == super::TransitionRole::Entrance {
                clip.display.from
            } else {
                clip.display.to
            });
        }
    }
    anchors.sort_by(f64::total_cmp);
    anchors.dedup();
    let mut bounded = Vec::new();
    for (group, breaks) in groups {
        let mut part = Vec::new();
        let mut part_breaks = Vec::new();
        for (index, word) in group.into_iter().enumerate() {
            let start = word["start"].as_f64().unwrap();
            let end = word["end"].as_f64().unwrap();
            if anchors.iter().any(|a| start < *a && *a < end) {
                return false;
            }
            if !part.is_empty() {
                let previous_end = part.last().and_then(|w: &Value| w["end"].as_f64()).unwrap();
                if anchors.iter().any(|a| previous_end <= *a && *a <= start) {
                    bounded.push((std::mem::take(&mut part), std::mem::take(&mut part_breaks)));
                }
            }
            if breaks.contains(&index) && !part.is_empty() {
                part_breaks.push(part.len());
            }
            part.push(word);
        }
        if !part.is_empty() {
            bounded.push((part, part_breaks));
        }
    }
    let mut replacements = Vec::new();
    for (group, breaks) in bounded {
        let from = group[0]["start"].as_f64().unwrap();
        let to = group.last().unwrap()["end"].as_f64().unwrap();
        if to <= from {
            return false;
        }
        let text = group
            .iter()
            .map(|w| w["word"].as_str().unwrap())
            .collect::<Vec<_>>()
            .join(" ");
        let template = originals
            .iter()
            .find(|old| {
                old.details
                    .get("words")
                    .and_then(Value::as_array)
                    .is_some_and(|words| words.contains(&group[0]))
            })
            .unwrap_or(&base);
        let mut clip = template.clone();
        clip.id = uuid::Uuid::new_v4().to_string();
        clip.display = TimeRange { from, to };
        clip.trim = TimeRange {
            from: 0.0,
            to: to - from,
        };
        clip.keyframe_ids.clear();
        for effect in &mut clip.applied_effects {
            effect.id = uuid::Uuid::new_v4().to_string();
        }
        clip.effect_ids = clip.applied_effects.iter().map(|e| e.id.clone()).collect();
        let Some(details) = clip.details.as_object_mut() else {
            return false;
        };
        details.insert("text".into(), json!(text));
        details.insert("words".into(), json!(group));
        details.insert("lineBreaks".into(), json!(breaks));
        if mode == "linesPerCaption" {
            details.insert("linesPerCaption".into(), json!(lines.unwrap()));
        } else {
            details.insert("wordsPerLine".into(), json!(mode));
            details.insert("linesPerCaption".into(), json!(1));
        }
        replacements.push(clip);
    }
    if replacements.is_empty() {
        return false;
    }
    // Restore anchored edges across silent gaps between the words and the
    // original clip boundary. Never move an edge across another replacement.
    let mut edge_map = std::collections::HashMap::new();
    for old in &originals {
        if preserve_edges(old) {
            let candidates: Vec<usize> = replacements
                .iter()
                .enumerate()
                .filter(|(_, c)| c.display.to > old.display.from && c.display.from < old.display.to)
                .map(|(i, _)| i)
                .collect();
            let (Some(first), Some(last)) = (
                candidates.iter().copied().min_by(|a, b| {
                    replacements[*a]
                        .display
                        .from
                        .total_cmp(&replacements[*b].display.from)
                }),
                candidates.iter().copied().max_by(|a, b| {
                    replacements[*a]
                        .display
                        .to
                        .total_cmp(&replacements[*b].display.to)
                }),
            ) else {
                return false;
            };
            replacements[first].display.from =
                replacements[first].display.from.min(old.display.from);
            replacements[last].display.to = replacements[last].display.to.max(old.display.to);
        }
        for role in [super::TransitionRole::Entrance, super::TransitionRole::Exit] {
            let is_anchored = project.transitions.values().any(|t| {
                (t.outgoing_clip_id == old.id
                    && super::transition_retarget::endpoint_role(t.placement, false) == role)
                    || (t.incoming_clip_id.as_ref() == Some(&old.id)
                        && super::transition_retarget::endpoint_role(t.placement, true) == role)
            });
            if !is_anchored {
                continue;
            }
            let candidate = replacements
                .iter_mut()
                .filter(|c| c.display.to > old.display.from && c.display.from < old.display.to)
                .min_by(|a, b| match role {
                    super::TransitionRole::Entrance => a.display.from.total_cmp(&b.display.from),
                    super::TransitionRole::Exit => b.display.to.total_cmp(&a.display.to),
                });
            let Some(candidate) = candidate else {
                return false;
            };
            match role {
                super::TransitionRole::Entrance => candidate.display.from = old.display.from,
                super::TransitionRole::Exit => candidate.display.to = old.display.to,
            }
            edge_map.insert(
                (old.id.clone(), role == super::TransitionRole::Entrance),
                candidate.id.clone(),
            );
        }
    }
    for replacement in &mut replacements {
        replacement.trim = TimeRange {
            from: 0.0,
            to: replacement.display.to - replacement.display.from,
        };
    }
    let actions = match super::plan_transition_actions(project, |id, role| {
        if !ids.iter().any(|old| old == id) {
            return super::EndpointMap::Identity;
        }
        edge_map
            .get(&(id.to_string(), role == super::TransitionRole::Entrance))
            .cloned()
            .map(super::EndpointMap::Retarget)
            .unwrap_or(super::EndpointMap::Lost)
    }) {
        Ok(actions) => actions,
        Err(_) => return false,
    };
    // Slice each original automation curve into the replacement's time range.
    // Build all bags before mutating the project so malformed curves fail atomically.
    let mut bags = std::collections::HashMap::new();
    for replacement in &replacements {
        let mut combined = serde_json::Map::new();
        for old in &originals {
            let Some(source) = project.keyframes_by_clip.get(&old.id) else {
                continue;
            };
            let lo = replacement.display.from.max(old.display.from);
            let hi = replacement.display.to.min(old.display.to);
            if hi <= lo {
                continue;
            }
            let duration = old.display.to - old.display.from;
            let mut slice = source.clone();
            if hi < old.display.to {
                let Some((left, _)) = super::keyframes::partition_keyframe_value(
                    &slice,
                    hi - old.display.from,
                    duration,
                ) else {
                    return false;
                };
                slice = left;
            }
            if lo > old.display.from {
                let Some((_, right)) = super::keyframes::partition_keyframe_value(
                    &slice,
                    lo - old.display.from,
                    hi - old.display.from,
                ) else {
                    return false;
                };
                slice = right;
            }
            let Some(tracks) = slice.as_object() else {
                return false;
            };
            for (property, track) in tracks {
                // Effect IDs are regenerated for each replacement clip. Keep
                // the corresponding automation attached to its new effect.
                let property = if let Some(rest) = property.strip_prefix("effect.") {
                    let Some((old_id, param)) = rest.split_once('.') else {
                        return false;
                    };
                    let Some(index) = old.applied_effects.iter().position(|e| e.id == old_id)
                    else {
                        return false;
                    };
                    let Some(effect) = replacement.applied_effects.get(index) else {
                        return false;
                    };
                    format!("effect.{}.{}", effect.id, param)
                } else {
                    property.clone()
                };
                let Some(mut track) = track.as_object().cloned() else {
                    return false;
                };
                let Some(keys) = track.get("keyframes").and_then(Value::as_array) else {
                    return false;
                };
                let mut moved = keys.clone();
                for key in &mut moved {
                    let Some(time) = key.get("time").and_then(Value::as_f64) else {
                        return false;
                    };
                    let Some(obj) = key.as_object_mut() else {
                        return false;
                    };
                    obj.insert("time".into(), json!(time + lo - replacement.display.from));
                    obj.insert("id".into(), json!(uuid::Uuid::new_v4().to_string()));
                }
                if let Some(existing) = combined.get_mut(&property).and_then(Value::as_object_mut) {
                    let Some(existing_keys) =
                        existing.get_mut("keyframes").and_then(Value::as_array_mut)
                    else {
                        return false;
                    };
                    existing_keys.extend(moved);
                    existing_keys.sort_by(|a, b| {
                        a["time"]
                            .as_f64()
                            .unwrap()
                            .total_cmp(&b["time"].as_f64().unwrap())
                    });
                    // Adjacent source clips may share a boundary. Keep the
                    // later curve's boundary value at that exact instant.
                    existing_keys.dedup_by(|a, b| {
                        if a["time"] == b["time"] {
                            *b = a.clone();
                            true
                        } else {
                            false
                        }
                    });
                } else {
                    track.insert("keyframes".into(), Value::Array(moved));
                    combined.insert(property, Value::Object(track));
                }
            }
        }
        if !combined.is_empty() {
            bags.insert(replacement.id.clone(), Value::Object(combined));
        }
    }
    for id in ids {
        project.keyframes_by_clip.remove(id);
        project.clips.remove(id);
        if let Some(track) = project.tracks.get_mut(&base.track_id) {
            track.clip_ids.retain(|x| x != id);
        }
    }
    super::apply_transition_actions(project, actions);
    project.keyframes_by_clip.extend(bags);
    let new_ids: Vec<_> = replacements.iter().map(|c| c.id.clone()).collect();
    let track = project
        .tracks
        .get_mut(&base.track_id)
        .expect("validated caption track");
    track.clip_ids.extend(new_ids.iter().cloned());
    for clip in replacements {
        project.clips.insert(clip.id.clone(), clip);
    }
    project.ui.selection = new_ids;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::EditorCommand;
    use crate::model::create_empty_project;
    use crate::reducer::{
        reduce,
        tests::helpers::{clip, track},
    };

    fn fixture() -> Project {
        let mut p = create_empty_project("captions");
        assert!(reduce(
            &mut p,
            EditorCommand::AddTrack {
                track: track("t", 0)
            }
        ));
        let mut c = clip("c", 0.0, 900.0);
        c.clip_type = ClipType::Caption;
        c.details = json!({"words": [
            {"word":"Hello", "start":0.0, "end":200.0},
            {"word":"world.", "start":200.0, "end":400.0},
            {"word":"Again", "start":600.0, "end":900.0}
        ]});
        assert!(reduce(
            &mut p,
            EditorCommand::AddClip {
                clip: c,
                trackId: Some("t".into())
            }
        ));
        p
    }

    #[test]
    fn punctuation_regroups_atomically_on_the_original_track() {
        let mut p = fixture();
        assert!(reduce(
            &mut p,
            EditorCommand::RegroupCaptions {
                clipIds: vec!["c".into()],
                mode: "punctuationOrPause".into(),
                linesPerCaption: None,
                wordWidths: None,
                spaceWidth: None,
                maxWidth: None,
            }
        ));
        assert!(!p.clips.contains_key("c"));
        let ids = &p.tracks["t"].clip_ids;
        assert_eq!(ids.len(), 2);
        assert_eq!(p.clips[&ids[0]].details["text"], "Hello world.");
        assert_eq!(p.clips[&ids[1]].display.from, 600.0);
        assert_eq!(&p.ui.selection, ids);
    }

    #[test]
    fn measured_lines_and_invalid_requests() {
        let mut p = fixture();
        let before = p.clone();
        assert!(!regroup(
            &mut p,
            &["c".into()],
            "linesPerCaption",
            Some(1),
            Some(&[10.0]),
            Some(2.0),
            Some(20.0)
        ));
        assert_eq!(p.clips, before.clips);
        assert!(regroup(
            &mut p,
            &["c".into()],
            "linesPerCaption",
            Some(2),
            Some(&[10.0, 10.0, 10.0]),
            Some(2.0),
            Some(20.0)
        ));
        assert_eq!(p.tracks["t"].clip_ids.len(), 2);
        let first = &p.clips[&p.tracks["t"].clip_ids[0]];
        assert_eq!(first.details["lineBreaks"], json!([1]));
    }

    #[test]
    fn locked_track_rejects_regroup() {
        let mut p = fixture();
        p.tracks.get_mut("t").unwrap().locked = true;
        assert!(!reduce(
            &mut p,
            EditorCommand::RegroupCaptions {
                clipIds: vec!["c".into()],
                mode: "singleWord".into(),
                linesPerCaption: None,
                wordWidths: None,
                spaceWidth: None,
                maxWidth: None,
            }
        ));
        assert!(p.clips.contains_key("c"));
    }
    #[test]
    fn regroup_preserves_automation_and_transition_edges() {
        use crate::model::{
            Transition, TransitionAlignment, TransitionEasing, TransitionHandles,
            TransitionPlacement,
        };
        let mut p = fixture();
        for (time, value) in [(0.0, 0.0), (900.0, 1.0)] {
            assert!(reduce(
                &mut p,
                EditorCommand::EditKeyframe {
                    clipId: "c".into(),
                    property: "opacity".into(),
                    keyframeId: None,
                    timeMs: Some(time),
                    patch: json!({"value": value, "interpolation":"linear"}),
                    defaultValue: Some(1.0),
                }
            ));
        }
        p.transitions.insert(
            "tr".into(),
            Transition {
                id: "tr".into(),
                kind: "fade".into(),
                outgoing_clip_id: "c".into(),
                incoming_clip_id: None,
                placement: TransitionPlacement::Out,
                duration_ms: 100.0,
                alignment: TransitionAlignment::Center,
                easing: TransitionEasing::Linear,
                params: Default::default(),
                reverse: false,
                handles: TransitionHandles {
                    left_available_ms: 100.0,
                    right_available_ms: 100.0,
                    warning: false,
                },
            },
        );
        assert!(regroup(
            &mut p,
            &["c".into()],
            "singleWord",
            None,
            None,
            None,
            None
        ));
        let tr = &p.transitions["tr"];
        assert_eq!(p.clips[&tr.outgoing_clip_id].display.to, 900.0);
        assert_eq!(tr.duration_ms, 100.0);
        let ids = &p.tracks["t"].clip_ids;
        assert_eq!(ids.len(), 3);
        assert!(ids.iter().all(|id| p.keyframes_by_clip.contains_key(id)));
        assert!(!p.keyframes_by_clip.contains_key("c"));
    }
    #[test]
    fn regroup_keeps_effect_automation_attached_to_new_effect_ids() {
        use crate::model::AppliedEffect;
        let mut p = fixture();
        let clip = p.clips.get_mut("c").unwrap();
        clip.applied_effects.push(AppliedEffect {
            id: "fx".into(),
            kind: "blur".into(),
            params: json!({}),
            enabled: true,
        });
        clip.effect_ids.push("fx".into());
        for (time, value) in [(0.0, 0.0), (900.0, 1.0)] {
            assert!(reduce(
                &mut p,
                EditorCommand::EditKeyframe {
                    clipId: "c".into(),
                    property: "effect.fx.amount".into(),
                    keyframeId: None,
                    timeMs: Some(time),
                    patch: json!({"value":value,"interpolation":"linear"}),
                    defaultValue: Some(0.0),
                }
            ));
        }
        assert!(regroup(
            &mut p,
            &["c".into()],
            "singleWord",
            None,
            None,
            None,
            None
        ));
        for id in &p.tracks["t"].clip_ids {
            let clip = &p.clips[id];
            let effect_id = &clip.applied_effects[0].id;
            assert_ne!(effect_id, "fx");
            let bag = &p.keyframes_by_clip[id];
            assert!(bag.get(format!("effect.{effect_id}.amount")).is_some());
            assert!(bag.get("effect.fx.amount").is_none());
        }
    }
}
