//! Track SubsystemAdapter conforming to Appendix B, §7, §8, and §10.1.
//!
//! Owns track identity, properties, ordering, and AUTHORITATIVE clip membership:
//! `track.id`, `track.name`, `track.clip_ids`, `track.order`,
//! `track.locked`, `track.muted`, `track.hidden`.
//!
//! # Architectural Invariant (§7.5, §8.2)
//! `Track.clip_ids` is the sole authoritative ordered membership of clips in tracks.
//! `Clip.track_id` is a derived, validated projection.

use crate::adapter::error::AdapterError;
use crate::adapter::traits::{CapabilitySet, SubsystemAdapter};
use crate::adapter::types::{
    Change, ChangeKind, Dependency, MergeOutcome, RestoreMutation, RestorePlan, SubsystemId,
    SubsystemState, Violation, ViolationSeverity,
};
use crate::merge::conflict::{ConflictKind, ConflictSide, MergeConflict};
use crate::merge::ordering::merge_sequence;
use crate::schema::property::{
    CollectionKind, IdentityRule, MergePolicy, PropertySchema, SupportLevel, Unit, ValueType,
};
use octavius_core::model::{Project, Track, TrackGroup, TrackType};
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet};

pub static TRACK_SCHEMA: &[PropertySchema] = &[
    PropertySchema {
        path: "track.id", value_type: ValueType::String, unit: Unit::Unitless,
        temporal: None, collection_kind: None, merge_policy: MergePolicy::Scalar,
        support_level: SupportLevel::FullySupported, identity: IdentityRule::EntityId,
        transient: false, since_schema: 1,
    },
    PropertySchema {
        path: "track.name", value_type: ValueType::String, unit: Unit::Unitless,
        temporal: None, collection_kind: None, merge_policy: MergePolicy::Scalar,
        support_level: SupportLevel::FullySupported, identity: IdentityRule::None,
        transient: false, since_schema: 1,
    },
    PropertySchema {
        path: "track.clip_ids", value_type: ValueType::Reference, unit: Unit::Unitless,
        temporal: None, collection_kind: Some(CollectionKind::OrderedMembership),
        merge_policy: MergePolicy::OrderedSequence, support_level: SupportLevel::FullySupported,
        identity: IdentityRule::None, transient: false, since_schema: 1,
    },
    PropertySchema {
        path: "track.order", value_type: ValueType::Integer, unit: Unit::Unitless,
        temporal: None, collection_kind: None, merge_policy: MergePolicy::Scalar,
        support_level: SupportLevel::FullySupported, identity: IdentityRule::None,
        transient: false, since_schema: 1,
    },
    PropertySchema {
        path: "track.locked", value_type: ValueType::Bool, unit: Unit::Unitless,
        temporal: None, collection_kind: None, merge_policy: MergePolicy::Scalar,
        support_level: SupportLevel::FullySupported, identity: IdentityRule::None,
        transient: false, since_schema: 1,
    },
    PropertySchema {
        path: "track.muted", value_type: ValueType::Bool, unit: Unit::Unitless,
        temporal: None, collection_kind: None, merge_policy: MergePolicy::Scalar,
        support_level: SupportLevel::FullySupported, identity: IdentityRule::None,
        transient: false, since_schema: 1,
    },
    PropertySchema {
        path: "track.hidden", value_type: ValueType::Bool, unit: Unit::Unitless,
        temporal: None, collection_kind: None, merge_policy: MergePolicy::Scalar,
        support_level: SupportLevel::FullySupported, identity: IdentityRule::None,
        transient: false, since_schema: 1,
    },
];

#[derive(Debug, Default, Clone)]
pub struct TrackAdapter;

impl TrackAdapter {
    pub fn new() -> Self { Self }
}

impl SubsystemAdapter for TrackAdapter {
    /// Track writes establish ordering before entity-dependent adapters run.
    fn write_order(&self) -> u32 { 0 }

    fn id(&self) -> SubsystemId { SubsystemId::new(SubsystemId::TRACK) }
    fn capabilities(&self) -> CapabilitySet { CapabilitySet::all() }
    fn schema(&self) -> &'static [PropertySchema] { TRACK_SCHEMA }

    fn read(&self, p: &Project) -> Result<SubsystemState, AdapterError> {
        let mut map = BTreeMap::new();
        for (track_id, track) in &p.tracks {
            map.insert(
                track_id.clone(),
                json!({
                    "id": track.id, "name": track.name, "order": track.order,
                    "locked": track.locked, "muted": track.muted, "hidden": track.hidden,
                    "clip_ids": track.clip_ids,
                }),
            );
        }
        Ok(SubsystemState::new(self.id(), json!({ "tracks": map }), 2))
    }

    fn diff(&self, base: &SubsystemState, target: &SubsystemState) -> Result<Vec<Change>, AdapterError> {
        let mut changes = Vec::new();
        let empty = serde_json::Map::new();
        let b_map = base.payload.get("tracks").and_then(|v| v.as_object()).unwrap_or(&empty);
        let t_map = target.payload.get("tracks").and_then(|v| v.as_object()).unwrap_or(&empty);

        for (id, val) in t_map {
            if !b_map.contains_key(id) {
                changes.push(Change {
                    path: "track".to_string(), entity_id: Some(id.clone()),
                    kind: ChangeKind::Added, before: None, after: Some(val.clone()),
                });
            }
        }
        for (id, val) in b_map {
            if !t_map.contains_key(id) {
                changes.push(Change {
                    path: "track".to_string(), entity_id: Some(id.clone()),
                    kind: ChangeKind::Deleted, before: Some(val.clone()), after: None,
                });
            }
        }
        for (id, b_val) in b_map {
            if let Some(t_val) = t_map.get(id) {
                if b_val != t_val {
                    changes.push(Change {
                        path: "track".to_string(), entity_id: Some(id.clone()),
                        kind: ChangeKind::Modified, before: Some(b_val.clone()), after: Some(t_val.clone()),
                    });
                }
            }
        }
        Ok(changes)
    }

    fn merge(
        &self, base: &SubsystemState, ours: &SubsystemState, theirs: &SubsystemState,
    ) -> Result<MergeOutcome, AdapterError> {
        let empty = serde_json::Map::new();
        let b_map = base.payload.get("tracks").and_then(|v| v.as_object()).unwrap_or(&empty);
        let o_map = ours.payload.get("tracks").and_then(|v| v.as_object()).unwrap_or(&empty);
        let t_map = theirs.payload.get("tracks").and_then(|v| v.as_object()).unwrap_or(&empty);

        let mut all_ids = HashSet::new();
        all_ids.extend(b_map.keys());
        all_ids.extend(o_map.keys());
        all_ids.extend(t_map.keys());

        let mut merged = serde_json::Map::new();
        let mut conflicts = Vec::new();

        for id in all_ids {
            let (b, o, t) = (b_map.get(id), o_map.get(id), t_map.get(id));
            match (b, o, t) {
                (None, Some(ov), None) => { merged.insert(id.clone(), ov.clone()); }
                (None, None, Some(tv)) => { merged.insert(id.clone(), tv.clone()); }
                (None, Some(ov), Some(tv)) => {
                    if ov == tv { merged.insert(id.clone(), ov.clone()); }
                    else {
                        conflicts.push(MergeConflict::new(
                            format!("track.{}", id), "track", id,
                            ConflictKind::ScalarDivergence, ConflictSide::Both, 1,
                            "Concurrent addition of divergent track",
                        ));
                        merged.insert(id.clone(), ov.clone());
                    }
                }
                (Some(_), None, None) => {}
                (Some(bv), None, Some(tv)) => {
                    if bv != tv {
                        conflicts.push(MergeConflict::new(
                            format!("track.{}", id), "track", id,
                            ConflictKind::ModifiedDeleted, ConflictSide::Both, 1,
                            "Track deleted in ours while modified in theirs",
                        ));
                    }
                }
                (Some(bv), Some(ov), None) => {
                    if bv != ov {
                        conflicts.push(MergeConflict::new(
                            format!("track.{}", id), "track", id,
                            ConflictKind::ModifiedDeleted, ConflictSide::Both, 1,
                            "Track modified in ours while deleted in theirs",
                        ));
                        merged.insert(id.clone(), ov.clone());
                    }
                }
                (Some(bv), Some(ov), Some(tv)) => {
                    let mut track_merged = ov.clone();
                    let b_clips = extract_str_vec(bv, "clip_ids");
                    let o_clips = extract_str_vec(ov, "clip_ids");
                    let t_clips = extract_str_vec(tv, "clip_ids");

                    let res = merge_sequence(
                        &format!("track.{}.clip_ids", id),
                        &b_clips, &o_clips, &t_clips,
                    );
                    conflicts.extend(res.conflicts);
                    track_merged["clip_ids"] = json!(res.order);

                    // Scalar properties
                    for prop in &["name", "order", "locked", "muted", "hidden"] {
                        let bp = bv.get(*prop);
                        let op = ov.get(*prop);
                        let tp = tv.get(*prop);
                        if op == tp || op == bp {
                            if let Some(tp_val) = tp { track_merged[*prop] = tp_val.clone(); }
                        } else if tp == bp {
                            if let Some(op_val) = op { track_merged[*prop] = op_val.clone(); }
                        } else {
                            conflicts.push(MergeConflict::new(
                                format!("track.{}.{}", id, prop), "track", id,
                                ConflictKind::ScalarDivergence, ConflictSide::Both, 1,
                                format!("Divergent track property '{}'", prop),
                            ));
                        }
                    }
                    merged.insert(id.clone(), track_merged);
                }
                (None, None, None) => {}
            }
        }

        let state = SubsystemState::new(self.id(), json!({ "tracks": merged }), 2);
        if conflicts.is_empty() { Ok(MergeOutcome::Merged(state)) }
        else { Ok(MergeOutcome::Conflicted { state, conflicts }) }
    }

    fn plan_restore(&self, p: &Project, s: &SubsystemState) -> Result<RestorePlan, AdapterError> {
        let mut plan = RestorePlan::new(self.id());
        let current = self.read(p)?;
        let empty = serde_json::Map::new();
        let cur = current.payload.get("tracks").and_then(|v| v.as_object()).unwrap_or(&empty);
        let tgt = s.payload.get("tracks").and_then(|v| v.as_object()).unwrap_or(&empty);

        for (id, val) in tgt {
            if !cur.contains_key(id) {
                plan.mutations.push(RestoreMutation::EntityAdded {
                    entity_type: "track".to_string(), entity_id: id.clone(), state: val.clone(),
                });
            } else if cur.get(id) != Some(val) {
                plan.mutations.push(RestoreMutation::FieldChanged {
                    entity_type: "track".to_string(), entity_id: id.clone(), field: "all".to_string(),
                    before: cur[id].clone(), after: val.clone(),
                });
            }
        }
        for (id, val) in cur {
            if !tgt.contains_key(id) {
                plan.mutations.push(RestoreMutation::EntityRemoved {
                    entity_type: "track".to_string(), entity_id: id.clone(), prior_state: val.clone(),
                });
            }
        }
        Ok(plan)
    }

    fn write(&self, candidate: &mut Project, s: &SubsystemState) -> Result<(), AdapterError> {
        let empty = serde_json::Map::new();
        let tracks_obj = s.payload.get("tracks").and_then(|v| v.as_object()).unwrap_or(&empty);

        // Mutate entities present in both (owned fields only); entities absent
        // from the state are deletions; entities missing from the candidate
        // are created minimally. Un-owned persistent fields
        // (track_type, group, paired_track_id) are never rebuilt.
        for (id, val) in tracks_obj {
            let name = val.get("name").and_then(|v| v.as_str()).unwrap_or("Track").to_string();
            let order = val.get("order").and_then(|v| v.as_i64()).map(|n| n as i32);
            let locked = val.get("locked").and_then(|v| v.as_bool());
            let muted = val.get("muted").and_then(|v| v.as_bool());
            let hidden = val.get("hidden").and_then(|v| v.as_bool());
            let clip_ids: Option<Vec<String>> = val.get("clip_ids").and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect());

            match candidate.tracks.get_mut(id) {
                Some(track) => {
                    track.name = name;
                    if let Some(v) = order { track.order = v; }
                    if let Some(v) = locked { track.locked = v; }
                    if let Some(v) = muted { track.muted = v; }
                    if let Some(v) = hidden { track.hidden = v; }
                    if let Some(v) = clip_ids { track.clip_ids = v; }
                }
                None => {
                    candidate.tracks.insert(
                        id.clone(),
                        Track {
                            id: id.clone(), track_type: TrackType::Video, group: TrackGroup::Video,
                            name, order: order.unwrap_or(0), locked: locked.unwrap_or(false),
                            muted: muted.unwrap_or(false), hidden: hidden.unwrap_or(false),
                            clip_ids: clip_ids.unwrap_or_default(), paired_track_id: None, format: None,
                        solo: false,
                        applied_effects: vec![],
                        },
                    );
                }
            }
        }
        let keep: std::collections::HashSet<&str> = tracks_obj.keys().map(|k| k.as_str()).collect();
        candidate.tracks.retain(|id, _| keep.contains(id.as_str()));
        Ok(())
    }

    fn validate(&self, p: &Project) -> Result<Vec<Violation>, AdapterError> {
        let mut violations = Vec::new();
        let mut seen_clips = HashMap::new();

        for (track_id, track) in &p.tracks {
            let mut track_seen_clips = HashSet::new();
            for clip_id in &track.clip_ids {
                // Check duplicate within same track
                if !track_seen_clips.insert(clip_id.clone()) {
                    violations.push(Violation {
                        code: "DUPLICATE_CLIP_IN_TRACK".to_string(),
                        path: format!("track.{}.clip_ids", track_id),
                        message: format!("Clip '{}' duplicated in track '{}'", clip_id, track_id),
                        severity: ViolationSeverity::Fatal,
                    });
                }
                // Check duplicate across tracks
                if let Some(other_track) = seen_clips.insert(clip_id.clone(), track_id.clone()) {
                    violations.push(Violation {
                        code: "DUPLICATE_CLIP_MEMBERSHIP".to_string(),
                        path: format!("track.{}.clip_ids", track_id),
                        message: format!("Clip '{}' belongs to multiple tracks: '{}' and '{}'", clip_id, other_track, track_id),
                        severity: ViolationSeverity::Fatal,
                    });
                }
            }
        }
        Ok(violations)
    }

    fn dependencies(&self, _p: &Project) -> Result<Vec<Dependency>, AdapterError> {
        Ok(Vec::new())
    }
}

fn extract_str_vec(v: &serde_json::Value, field: &str) -> Vec<String> {
    v.get(field).and_then(|a| a.as_array())
        .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default()
}
