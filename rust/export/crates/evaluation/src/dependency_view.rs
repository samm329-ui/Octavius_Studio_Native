//! Immutable lookup tables for the timeline revision used by indexed evaluation.
//! The project remains authoritative. These tables only resolve its vector positions.

use std::collections::HashMap;

use ner_snapshot::{Clip, ProjectState, Track};

pub(crate) struct DependencyView {
    clips: HashMap<String, usize>,
    tracks: HashMap<String, usize>,
    transitions_by_clip: HashMap<String, Vec<usize>>,
}

impl DependencyView {
    pub(crate) fn build(project: &ProjectState) -> Self {
        let mut clips = HashMap::new();
        let mut tracks = HashMap::new();
        let mut transitions_by_clip: HashMap<String, Vec<usize>> = HashMap::new();
        // Match the first-entry semantics of the reference evaluator's `find`.
        for (index, clip) in project.clips.iter().enumerate() {
            clips.entry(clip.id.clone()).or_insert(index);
        }
        for (index, track) in project.tracks.iter().enumerate() {
            tracks.entry(track.id.clone()).or_insert(index);
        }
        for (index, transition) in project.transitions.iter().enumerate() {
            transitions_by_clip
                .entry(transition.outgoing_clip_id.clone())
                .or_default()
                .push(index);
            if let Some(incoming) = &transition.incoming_clip_id {
                if incoming != &transition.outgoing_clip_id {
                    transitions_by_clip
                        .entry(incoming.clone())
                        .or_default()
                        .push(index);
                }
            }
        }
        Self {
            clips,
            tracks,
            transitions_by_clip,
        }
    }

    pub(crate) fn clip<'a>(&self, project: &'a ProjectState, id: &str) -> Option<&'a Clip> {
        project.clips.get(*self.clips.get(id)?)
    }

    pub(crate) fn track<'a>(&self, project: &'a ProjectState, id: &str) -> Option<&'a Track> {
        project.tracks.get(*self.tracks.get(id)?)
    }

    pub(crate) fn transitions(&self, clip_id: &str) -> &[usize] {
        self.transitions_by_clip
            .get(clip_id)
            .map_or(&[], Vec::as_slice)
    }

    pub(crate) fn retained_bytes(&self) -> usize {
        let map_bytes = |map: &HashMap<String, usize>| {
            map.capacity() * std::mem::size_of::<(String, usize)>()
                + map.keys().map(String::capacity).sum::<usize>()
        };
        map_bytes(&self.clips)
            + map_bytes(&self.tracks)
            + self.transitions_by_clip.capacity() * std::mem::size_of::<(String, Vec<usize>)>()
            + self
                .transitions_by_clip
                .iter()
                .map(|(id, indices)| {
                    id.capacity() + indices.capacity() * std::mem::size_of::<usize>()
                })
                .sum::<usize>()
    }
}
