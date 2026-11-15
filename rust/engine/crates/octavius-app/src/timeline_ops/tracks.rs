use crate::dispatch::Store;
use octavius_core::commands::{add_track, move_clip, remove_track, set_selection, update_track};
use octavius_core::model::{ClipType, Track, TrackGroup, TrackType};
use octavius_core::selectors::{select_ordered_tracks, select_track_clips};

// ---------------------------------------------------------------------------
// Lane layout math (`timeline/new-track-drop-resolver.ts` — group order,
// separator, default lane height; feeds the Slint lane projection)
// ---------------------------------------------------------------------------

/// TS `GROUP_ORDER` (selectors.ts:211-216): DOM render order, first = behind.
fn group_rank(g: &TrackGroup) -> u8 {
    match g {
        TrackGroup::Video => 0,
        TrackGroup::Audio => 1,
        TrackGroup::Text => 2,
        TrackGroup::Subtitle => 3,
    }
}

/// Track ids in TS `selectOrderedTracks` order (selectors.ts:218-236).
///
/// Two things matter here and both were previously wrong:
///
/// 1. The **source list is the root sequence's `trackIds` array**, not the
///    track map. TS maps `trackIds → tracks` and filters out missing ones, so
///    a track that is absent from `trackIds` is *never rendered*. Iterating a
///    `HashMap` also made the order non-deterministic for tracks that tie on
///    `(group, order)`.
/// 2. The sort is **stable** (`Array.prototype.sort` is stable; Rust's
///    `sort_by` is a stable merge sort), so ties keep `trackIds` order.
pub fn ordered_track_ids(project: &octavius_core::model::Project) -> Vec<String> {
    let Some(seq) = project.sequences.get(&project.root_sequence_id) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = seq
        .track_ids
        .iter()
        .filter(|id| project.tracks.contains_key(*id))
        .cloned()
        .collect();
    ids.sort_by(|a, b| {
        let ta = &project.tracks[a];
        let tb = &project.tracks[b];
        group_rank(&group_of(ta))
            .cmp(&group_rank(&group_of(tb)))
            .then_with(|| ta.order.cmp(&tb.order))
    });
    ids
}

/// Lane stack in TS **display** order — `getTrackGroups(displayTracks)`
/// (`timeline.tsx:150-176`).
///
/// Groups emit in `subtitle → text → video → audio` order, non-empty only,
/// with `GROUP_SEPARATOR_HEIGHT` between groups. Crucially the visual groups
/// are **reversed** — TS comment verbatim: *"Visual tracks (video/text/subtitle)
/// grow upward: reverse so V2 renders above V1"*. Audio keeps ascending order.
///
/// The previous implementation sorted ascending and never reversed, so V1
/// rendered at the top of the video group instead of the bottom. The
/// authoritative restatement is `new-track-drop-resolver.ts:57-61`:
/// *"video tracks reversed so the highest-order track renders topmost"*.
pub fn ordered_lanes(project: &octavius_core::model::Project) -> Vec<(String, TrackGroup)> {
    let ordered = ordered_track_ids(project);
    let mut out: Vec<(String, TrackGroup)> = Vec::with_capacity(ordered.len());
    for group in [
        TrackGroup::Subtitle,
        TrackGroup::Text,
        TrackGroup::Video,
        TrackGroup::Audio,
    ] {
        let mut ids: Vec<String> = ordered
            .iter()
            .filter(|id| group_of(&project.tracks[*id]) == group)
            .cloned()
            .collect();
        if group != TrackGroup::Audio {
            ids.reverse();
        }
        for id in ids {
            out.push((id, group.clone()));
        }
    }
    out
}

/// Lane group of a track (shared by lane layout + drop validation).
pub fn group_of(track: &Track) -> TrackGroup {
    match track.track_type {
        TrackType::Audio => TrackGroup::Audio,
        TrackType::Caption => TrackGroup::Subtitle,
        TrackType::Text => TrackGroup::Text,
        _ => TrackGroup::Video,
    }
}

/// Y of the top edge of the topmost video lane (TS `getTopVideoLaneTopY`):
/// groups run subtitle → text → video → audio with a separator between
/// non-empty groups; the video origin is returned before any video lane.
pub fn top_video_lane_top_y(
    lanes: &[(String, TrackGroup)],
    lane_h: f64,
    separator_h: f64,
) -> Option<f64> {
    let order = [
        TrackGroup::Subtitle,
        TrackGroup::Text,
        TrackGroup::Video,
        TrackGroup::Audio,
    ];
    let mut y = 0.0;
    let mut started = false;
    for group in order {
        let n = lanes.iter().filter(|(_, g)| *g == group).count();
        if n == 0 {
            continue;
        }
        if group == TrackGroup::Video {
            return Some(y);
        }
        if started {
            y += separator_h;
        }
        y += n as f64 * lane_h;
        started = true;
    }
    None
}

// ---------------------------------------------------------------------------
// Track-select forward (`engine/track-select.ts` — pure; TTR blocked by the
// cross-module import rule, so this is a minimal port over native selectors)
// ---------------------------------------------------------------------------
/// Premiere-style forward selection: boundary = clicked clip's
/// `display.from` (or `origin_ms` for empty clicks, never the playhead);
/// clips at/after the boundary on the anchor track — or every track when
/// `all_tracks` (shift / empty click) — plus linked companions. Selection
/// is UI state: the caller dispatches, never an undo entry by itself.
pub fn track_forward_selection(
    store: &Store,
    anchor_clip_id: Option<&str>,
    origin_ms: f64,
    all_tracks: bool,
) -> Vec<String> {
    let anchor = anchor_clip_id.and_then(|id| store.project.clips.get(id));
    let boundary = anchor.map(|c| c.display.from).unwrap_or(origin_ms);
    let track_ids: Vec<String> = if all_tracks {
        select_ordered_tracks(&store.project)
            .iter()
            .map(|t| t.id.clone())
            .collect()
    } else {
        match anchor {
            Some(c) => vec![c.track_id.clone()],
            None => vec![],
        }
    };
    if track_ids.is_empty() {
        return vec![];
    }
    let mut out = std::collections::BTreeSet::new();
    for track_id in &track_ids {
        for clip in select_track_clips(&store.project, track_id) {
            if clip.display.from >= boundary {
                out.insert(clip.id.clone());
                for linked in linked_clip_ids_for(&store.project, &clip.id) {
                    out.insert(linked);
                }
            }
        }
    }
    out.into_iter().collect()
}

/// Link-group expansion over a borrowed project (track-select fan-out).
fn linked_clip_ids_for(project: &octavius_core::model::Project, clip_id: &str) -> Vec<String> {
    let Some(clip) = project.clips.get(clip_id) else {
        return vec![];
    };
    match &clip.link_group_id {
        None => vec![clip_id.to_string()],
        Some(group) => {
            let mut ids: Vec<String> = project
                .clips
                .values()
                .filter(|c| c.link_group_id.as_deref() == Some(group.as_str()))
                .map(|c| c.id.clone())
                .collect();
            ids.sort();
            ids
        }
    }
}

/// `trackSelect` click: forward-select from the anchor (shift = all tracks).
pub fn select_track_forward(store: &mut Store, clip_id: &str, all_tracks: bool) -> bool {
    if !store.project.clips.contains_key(clip_id) {
        return false;
    }
    let ids = track_forward_selection(store, Some(clip_id), 0.0, all_tracks);
    store.dispatch(set_selection(ids))
}

/// `trackSelect` empty click: forward-select across all tracks from click time.
pub fn select_track_forward_from_time(store: &mut Store, origin_ms: f64) -> bool {
    let ids = track_forward_selection(store, None, origin_ms, true);
    store.dispatch(set_selection(ids))
}

// ---------------------------------------------------------------------------
// Track create/delete + header toggles (`timeline/track-headers.tsx`)
// ---------------------------------------------------------------------------

/// TS `deriveFileTypeGroup` for clips: which lane group a clip belongs to.
pub fn clip_group(clip_type: &ClipType) -> TrackGroup {
    match clip_type {
        ClipType::Audio => TrackGroup::Audio,
        ClipType::Text => TrackGroup::Text,
        ClipType::Caption => TrackGroup::Subtitle,
        _ => TrackGroup::Video,
    }
}

pub(crate) fn track_number(name: &str) -> i32 {
    // TS `/[0-9]+/` first match; no digits → 1.
    let digits: String = name
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<i32>().unwrap_or(1)
}

/// TS quick-add (`handleAddTrack`): `V{max+1}` over digit-bearing video names,
/// order = video lane count. nanoid → uuid is the only adaptation.
pub fn add_video_track(store: &mut Store) -> String {
    let video: Vec<&Track> = store
        .project
        .tracks
        .values()
        .filter(|t| group_of(t) == TrackGroup::Video)
        .collect();
    let max_num = video
        .iter()
        .map(|t| track_number(&t.name))
        .max()
        .unwrap_or(0);
    let id = uuid::Uuid::new_v4().to_string();
    store.dispatch(add_track(Track {
        id: id.clone(),
        track_type: TrackType::Video,
        group: TrackGroup::Video,
        name: format!("V{}", max_num + 1),
        order: video.len() as i32,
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

/// TS `computeNewVideoTrackIdentity` (new-track-drop-resolver): highest
/// `V{n}` + 1 with strict `^V(\d+)$`, order = highest order + 1. Used by the
/// drag-commit new-lane path (unlike quick-add, no renaming is required).
pub fn new_video_track_identity(store: &Store) -> (String, i32) {
    let mut max_num = 0;
    let mut max_order = -1;
    // TS `computeNewVideoTrackIdentity(tracks)` is always called with
    // `selectOrderedTracks` output (timeline.tsx:1262/1575/1887), so the scan
    // must cover exactly the root sequence's members — not the whole map.
    for id in ordered_track_ids(&store.project) {
        let t = &store.project.tracks[&id];
        if group_of(t) != TrackGroup::Video {
            continue;
        }
        if let Some(rest) = t
            .name
            .strip_prefix('V')
            .or_else(|| t.name.strip_prefix('v'))
        {
            if rest.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(n) = rest.parse::<i32>() {
                    max_num = max_num.max(n);
                }
            }
        }
        max_order = max_order.max(t.order);
    }
    (format!("V{}", max_num + 1), max_order + 1)
}

// ---------------------------------------------------------------------------
// Track mutations & preview zone
// ---------------------------------------------------------------------------

/// TS `handleDeleteTracks` single-group core: descending deletes; survivors
/// after each index with parseable `P{n}` names shift to `P{n-1}` + order-1.
/// Clips on removed lanes are lost via the reducer (TS deletes them first).
pub fn delete_tracks(store: &mut Store, track_ids: &[String]) -> bool {
    let mut changed = false;
    // Group survivors by group prefix in order; process per group like TS.
    for (group, prefix) in [
        (TrackGroup::Video, "V"),
        (TrackGroup::Audio, "A"),
        (TrackGroup::Text, "T"),
        (TrackGroup::Subtitle, "S"),
    ] {
        let mut lanes: Vec<(String, i32, String)> = store
            .project
            .tracks
            .values()
            .filter(|t| group_of(t) == group)
            .map(|t| (t.id.clone(), t.order, t.name.clone()))
            .collect();
        lanes.sort_by_key(|(_, order, _)| *order);
        let mut delete_idx: Vec<usize> = track_ids
            .iter()
            .filter_map(|id| lanes.iter().position(|(lid, _, _)| lid == id))
            .collect();
        delete_idx.sort_unstable_by(|a, b| b.cmp(a));
        for idx in delete_idx {
            for j in (idx + 1)..lanes.len() {
                let (ref nid, _, ref nname) = lanes[j];
                if let Some(num) = nname
                    .strip_prefix(prefix)
                    .and_then(|r| r.parse::<i32>().ok())
                {
                    changed |= store.dispatch(update_track(
                        nid,
                        None,
                        None,
                        None,
                        Some(format!("{prefix}{}", num - 1)),
                        Some(j as i32 - 1),
                    ));
                    lanes[j].1 -= 1;
                    lanes[j].2 = format!("{prefix}{}", num - 1);
                }
            }
            let (rid, _, _) = lanes.remove(idx);
            changed |= store.dispatch(remove_track(&rid));
        }
    }
    changed
}

/// Header toggles (TS `toggleLock/toggleMute/toggleHide` — plain negation).
pub fn toggle_track_lock(store: &mut Store, track_id: &str) -> bool {
    let Some(t) = store.project.tracks.get(track_id) else {
        return false;
    };
    let next = !t.locked;
    store.dispatch(update_track(track_id, Some(next), None, None, None, None))
}

pub fn toggle_track_mute(store: &mut Store, track_id: &str) -> bool {
    let Some(t) = store.project.tracks.get(track_id) else {
        return false;
    };
    let next = !t.muted;
    store.dispatch(update_track(track_id, None, Some(next), None, None, None))
}

pub fn toggle_track_hide(store: &mut Store, track_id: &str) -> bool {
    let Some(t) = store.project.tracks.get(track_id) else {
        return false;
    };
    let next = !t.hidden;
    store.dispatch(update_track(track_id, None, None, Some(next), None, None))
}

/// TS `shouldActivateNewTrackPreview` core rule (new-track-drop-resolver):
/// video-group drag + existing video lanes + no real lane under the pointer
/// + pointer above the top video lane's top edge. Returns the ghost lane's
/// top y and the computed `V{n+1}` label for presentation.
pub fn preview_zone(
    store: &Store,
    clip_id: &str,
    hit_track_id: Option<&str>,
    relative_y: f64,
    lane_h: f64,
    separator_h: f64,
) -> Option<(f64, String)> {
    let clip = store.project.clips.get(clip_id)?;
    if clip_group(&clip.clip_type) != TrackGroup::Video {
        return None;
    }
    if hit_track_id.is_some() {
        return None;
    }
    let lanes = ordered_lanes(&store.project);
    if !lanes.iter().any(|(_, g)| *g == TrackGroup::Video) {
        return None;
    }
    let top = top_video_lane_top_y(&lanes, lane_h, separator_h)?;
    if relative_y < top {
        Some((top, new_video_track_identity(store).0))
    } else {
        None
    }
}

/// TS mouseup preview commit (`handleMouseUp`): create the computed video
/// lane and move the dragged clip into it at its current position — inside
/// the caller's still-open batch so create + move share one undo entry.
pub fn commit_preview_lane(store: &mut Store, clip_id: &str) -> bool {
    let Some(clip) = store.project.clips.get(clip_id).cloned() else {
        return false;
    };
    if clip_group(&clip.clip_type) != TrackGroup::Video {
        return false;
    }
    if !store
        .project
        .tracks
        .values()
        .any(|t| group_of(t) == TrackGroup::Video)
    {
        return false;
    }
    let (name, order) = new_video_track_identity(store);
    let id = uuid::Uuid::new_v4().to_string();
    store.dispatch(add_track(Track {
        id: id.clone(),
        track_type: TrackType::Video,
        group: TrackGroup::Video,
        name,
        order,
        locked: false,
        muted: false,
        hidden: false,
        clip_ids: vec![],
        paired_track_id: None, format: None,
    solo: false,
    applied_effects: vec![],
    }));
    let from = store
        .project
        .clips
        .get(clip_id)
        .map(|c| c.display.from)
        .unwrap_or(0.0);
    store.dispatch(move_clip(clip_id, from, Some(id)))
}
