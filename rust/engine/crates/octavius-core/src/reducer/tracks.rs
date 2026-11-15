#![allow(non_snake_case)]

use crate::model::{ClipType, Project, Track, TrackGroup, TrackType};

pub(crate) fn clip_required_track_group(clip_type: &ClipType) -> TrackGroup {
    match clip_type {
        ClipType::Audio => TrackGroup::Audio,
        ClipType::Text => TrackGroup::Text,
        ClipType::Caption => TrackGroup::Subtitle,
        _ => TrackGroup::Video,
    }
}

pub(crate) fn validate_clip_move_to_track(clip_type: &ClipType, target_group: &TrackGroup) -> bool {
    &clip_required_track_group(clip_type) == target_group
}

pub(crate) fn track_type_prefix(track_type: &TrackType) -> &'static str {
    match track_type {
        TrackType::Video | TrackType::Overlay => "V",
        TrackType::Text => "T",
        TrackType::Caption => "S",
        _ => "A",
    }
}

pub(crate) fn track_number_suffix(name: &str, prefix: &str) -> i64 {
    name.strip_prefix(prefix)
        .map(|rest| {
            rest.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<i64>()
                .unwrap_or(0)
        })
        .unwrap_or(0)
}

pub(crate) fn max_track_number(project: &Project, prefix: &str) -> i64 {
    project
        .tracks
        .values()
        .map(|t| track_number_suffix(&t.name, prefix))
        .fold(0, i64::max)
}

pub(crate) fn insert_track_at(project: &mut Project, source_track_id: &str, delta: i32) -> bool {
    let src = match project.tracks.get(source_track_id) {
        Some(t) => t.clone(),
        None => return false,
    };
    let root = project.root_sequence_id.clone();
    let Some(seq) = project.sequences.get_mut(&root) else {
        return false;
    };
    let source_index = seq.track_ids.iter().position(|id| id == source_track_id);
    let insert_index = if delta < 0 {
        source_index.unwrap_or_else(|| seq.track_ids.len().saturating_sub(1))
    } else {
        source_index.map(|i| i + 1).unwrap_or(0)
    };
    let new_order = src.order + delta;
    let id = uuid::Uuid::new_v4().to_string();
    let track = Track {
        id: id.clone(),
        track_type: src.track_type.clone(),
        group: src.group.clone(),
        name: format!("{}{}", track_type_prefix(&src.track_type), new_order),
        order: new_order,
        locked: false,
        muted: false,
        hidden: false,
        clip_ids: Vec::new(),
        paired_track_id: None, format: None,
    solo: false,
    applied_effects: vec![],
    };
    if insert_index >= seq.track_ids.len() {
        seq.track_ids.push(id.clone());
    } else {
        seq.track_ids.insert(insert_index, id.clone());
    }
    project.tracks.insert(id, track);
    true
}
