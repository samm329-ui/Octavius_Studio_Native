//! Diagnostic estimates of owned project payload. No allocator or admission decisions use these values.
use octavius_core::model::{Clip, Project, Sequence, Track, Transition};
use parking_lot::Mutex;
use serde_json::Value;
use std::collections::HashMap;
use std::mem::size_of;
use std::sync::{Arc, Weak};

struct Entry {
    project: Weak<Project>,
    building: bool,
}
#[derive(Default)]
pub(crate) struct ProjectMemoryTracker {
    entries: Mutex<Vec<Entry>>,
}
pub(crate) struct BuildGuard<'a> {
    tracker: &'a ProjectMemoryTracker,
    project: Weak<Project>,
}
impl Drop for BuildGuard<'_> {
    fn drop(&mut self) {
        if let Some(entry) = self
            .tracker
            .entries
            .lock()
            .iter_mut()
            .find(|e| e.project.ptr_eq(&self.project))
        {
            entry.building = false;
        }
    }
}
impl ProjectMemoryTracker {
    pub(crate) fn track<'a>(&'a self, project: &Arc<Project>) -> BuildGuard<'a> {
        let weak = Arc::downgrade(project);
        let mut entries = self.entries.lock();
        entries.retain(|e| e.project.strong_count() > 0);
        entries.push(Entry {
            project: weak.clone(),
            building: true,
        });
        BuildGuard {
            tracker: self,
            project: weak,
        }
    }
    pub(crate) fn owners(
        &self,
        active: Option<*const Project>,
        published: &[*const Project],
    ) -> Vec<(&'static str, Arc<Project>)> {
        let mut entries = self.entries.lock();
        entries.retain(|e| e.project.strong_count() > 0);
        entries
            .iter()
            .filter_map(|e| {
                let project = e.project.upgrade()?;
                let ptr = Arc::as_ptr(&project);
                let owner = if Some(ptr) == active {
                    "active"
                } else if published.contains(&ptr) {
                    "retired"
                } else if e.building {
                    "building"
                } else {
                    "other_retained"
                };
                Some((owner, project))
            })
            .collect()
    }
}

fn strings(values: &[String]) -> usize {
    values.iter().map(String::capacity).sum()
}
fn opt(value: &Option<String>) -> usize {
    value.as_ref().map_or(0, String::capacity)
}
fn vector<T>(values: &Vec<T>, payload: impl Fn(&T) -> usize) -> usize {
    values.capacity() * size_of::<T>() + values.iter().map(payload).sum::<usize>()
}
fn upload(u: &octavius_core::model::UploadedFile) -> usize {
    u.id.capacity()
        + u.file_name.capacity()
        + u.file_path.capacity()
        + u.content_type.capacity()
        + u.object_url.capacity()
        + u.status.capacity()
        + opt(&u.color)
        + opt(&u.folder_id)
        + u.probe.as_ref().map_or(0, json)
        + opt(&u.persist_status)
        + opt(&u.asset_ref)
        + opt(&u.decode_strategy)
        + opt(&u.native_path)
        + opt(&u.source_url)
}
fn asset(a: &octavius_core::model::MediaAsset) -> usize {
    a.id.capacity()
        + a.name.capacity()
        + a.kind.capacity()
        + a.probe.as_ref().map_or(0, json)
        + opt(&a.persist_status)
        + opt(&a.asset_ref)
        + opt(&a.decode_strategy)
        + opt(&a.native_path)
        + opt(&a.source_url)
        + opt(&a.content_hash)
        + a.provenance.as_ref().map_or(0, |v| {
            opt(&v.source_url)
                + opt(&v.source_domain)
                + opt(&v.original_url)
                + opt(&v.creator)
                + opt(&v.license_name)
                + opt(&v.license_url)
                + v.sha256.capacity()
        })
        + a.proxy.as_ref().map_or(0, |v| {
            v.proxy_asset_id.capacity()
                + v.blob_hash.capacity()
                + v.path.capacity()
                + v.profile_id.capacity()
                + opt(&v.source_content_hash)
        })
}
fn json(value: &Value) -> usize {
    match value {
        Value::String(s) => s.capacity(),
        Value::Array(a) => a.capacity() * size_of::<Value>() + a.iter().map(json).sum::<usize>(),
        Value::Object(m) => m
            .iter()
            .map(|(k, v)| size_of::<(String, Value)>() + k.capacity() + json(v))
            .sum(),
        _ => 0,
    }
}
fn effects(values: &Vec<octavius_core::model::AppliedEffect>) -> usize {
    values.capacity() * size_of::<octavius_core::model::AppliedEffect>()
        + values
            .iter()
            .map(|e| e.id.capacity() + e.kind.capacity() + json(&e.params))
            .sum::<usize>()
}
fn clip(c: &Clip) -> usize {
    c.id.capacity()
        + c.track_id.capacity()
        + c.name.capacity()
        + opt(&c.asset_id)
        + json(&c.details)
        + c.metadata.as_ref().map_or(0, json)
        + effects(&c.applied_effects)
        + c.effect_ids.capacity() * size_of::<String>()
        + strings(&c.effect_ids)
        + c.keyframe_ids.capacity() * size_of::<String>()
        + strings(&c.keyframe_ids)
        + opt(&c.link_group_id)
        + opt(&c.rotoscope_source_track_id)
        + opt(&c.rotoscope_matte_set_id)
        + opt(&c.rotoscope_matte_quality)
        + opt(&c.label)
        + c.merged_clip_data.as_ref().map_or(0, |v| {
            v.capacity() * size_of::<Clip>() + v.iter().map(clip).sum::<usize>()
        })
}
fn track(t: &Track) -> usize {
    t.id.capacity()
        + t.name.capacity()
        + opt(&t.paired_track_id)
        + t.clip_ids.capacity() * size_of::<String>()
        + strings(&t.clip_ids)
        + effects(&t.applied_effects)
}
fn sequence(s: &Sequence) -> usize {
    s.id.capacity()
        + s.name.capacity()
        + s.track_ids.capacity() * size_of::<String>()
        + strings(&s.track_ids)
        + s.background.bg_type.capacity()
        + s.background.value.capacity()
}
fn transition(t: &Transition) -> usize {
    t.id.capacity()
        + t.kind.capacity()
        + t.outgoing_clip_id.capacity()
        + opt(&t.incoming_clip_id)
        + map(&t.params, json)
}
fn map<V>(values: &HashMap<String, V>, payload: impl Fn(&V) -> usize) -> usize {
    values
        .iter()
        .map(|(k, v)| size_of::<(String, V)>() + k.capacity() + payload(v))
        .sum()
}

/// Partial payload estimate for the cloned Project. Counts known string capacities,
/// vector storage and map entries. Excludes allocator/hash-table overhead, spare map
/// capacity, some typed nested fields, renderer state, providers, fonts and GPU memory.
pub(crate) fn known_payload_bytes(p: &Project) -> usize {
    size_of::<Project>()
        + p.id.capacity()
        + p.name.capacity()
        + p.root_sequence_id.capacity()
        + map(&p.sequences, sequence)
        + map(&p.tracks, track)
        + map(&p.clips, clip)
        + map(&p.transitions, transition)
        + map(&p.assets, json)
        + map(&p.effects, json)
        + map(&p.captions, json)
        + map(&p.keyframes, json)
        + map(&p.markers, json)
        + map(&p.keyframes_by_clip, json)
        + json(&p.global_grading.params)
        + vector(&p.uploads, upload)
        + vector(&p.media_assets, asset)
        + vector(&p.folders, |v| v.id.capacity() + v.name.capacity())
        + vector(&p.fonts, |v| {
            v.name.capacity()
                + v.post_script_name.capacity()
                + opt(&v.url)
                + opt(&v.category)
                + opt(&v.preview)
        })
        + vector(&p.timeline_markers, |v| {
            v.id.capacity()
                + v.label.capacity()
                + v.marker_type.capacity()
                + opt(&v.clip_id)
                + opt(&v.notes)
        })
        + vector(&p.source_markers, |v| {
            v.id.capacity() + v.asset_id.capacity() + opt(&v.name) + opt(&v.comment)
        })
        + p.ui.selection.capacity() * size_of::<String>()
        + strings(&p.ui.selection)
        + json(&p.ui.guides)
        + vector(&p.ui.folder_videos, json)
        + p.ui.export_output.as_ref().map_or(0, json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_payload_and_owner_lifetimes_are_distinct() {
        let tracker = ProjectMemoryTracker::default();
        let mut project = octavius_core::model::create_empty_project("test");
        let baseline = known_payload_bytes(&project);
        project.captions.insert(
            "caption".into(),
            serde_json::json!({"text": "x".repeat(4096)}),
        );
        assert!(known_payload_bytes(&project) >= baseline + 4096);
        let project = Arc::new(project);
        let guard = tracker.track(&project);
        assert_eq!(tracker.owners(None, &[])[0].0, "building");
        let ptr = Arc::as_ptr(&project);
        assert_eq!(tracker.owners(Some(ptr), &[ptr])[0].0, "active");
        assert_eq!(tracker.owners(None, &[ptr])[0].0, "retired");
        drop(guard);
        assert_eq!(tracker.owners(None, &[])[0].0, "other_retained");
        drop(project);
        assert!(tracker.owners(None, &[]).is_empty());
    }
}
