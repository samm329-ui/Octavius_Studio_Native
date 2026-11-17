//! Zero-copy views over the canonical project document for the audio session.
//!
//! The audio session is **not a second data structure**: it is the subset of the `Project`
//! the audio path consumes — audio/group-audio tracks, their clips, applied effects, and the
//! keyframe registry entries those clips reference. Nothing is copied, duplicated or persisted;
//! every field the mixer/export/session adapters read comes from the project every time.

use octavius_core::model::{Clip, Project, Track, TrackType};

/// Zero-copy audio-session view over a borrowed project.
pub struct AudioSessionView<'a> {
    pub project: &'a Project,
}

impl<'a> AudioSessionView<'a> {
    #[must_use]
    pub fn new(project: &'a Project) -> Self {
        Self { project }
    }

    /// Audio-group tracks in timeline order.
    #[must_use]
    pub fn audio_tracks(&self) -> Vec<&'a Track> {
        let mut v: Vec<&Track> = self
            .project
            .tracks
            .values()
            .filter(|t| t.group == octavius_core::model::TrackGroup::Audio || t.track_type == TrackType::Audio)
            .collect();
        v.sort_by_key(|t| (t.order, t.id.clone()));
        v
    }

    /// All clips on audio tracks, in (track order, clip display order, id).
    #[must_use]
    pub fn audio_clips(&self) -> Vec<&'a Clip> {
        let mut out = Vec::new();
        for t in self.audio_tracks() {
            out.extend(self.audio_clips_on(&t.id));
        }
        out
    }

    /// The clips of one specific track, in (order, clip display position, id).
    #[must_use]
    pub fn audio_clips_on(&self, track_id: &str) -> Vec<&'a Clip> {
        let mut v: Vec<&Clip> = self
            .project
            .tracks
            .get(track_id)
            .map(|t| {
                t.clip_ids
                    .iter()
                    .filter_map(|cid| self.project.clips.get(cid))
                    .collect()
            })
            .unwrap_or_default();
        v.sort_by(|a, b| a.display.from.total_cmp(&b.display.from).then(a.id.cmp(&b.id)));
        v
    }

    /// Counts for reports.
    #[must_use]
    pub fn stats(&self) -> SessionStats {
        let tracks = self.audio_tracks().len();
        let clips = self.audio_clips();
        let effects = clips.iter().map(|c| c.applied_effects.len()).sum::<usize>()
            + self.audio_tracks().iter().map(|t| t.applied_effects.len()).sum::<usize>();
        SessionStats { tracks, clips: clips.len(), effects }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionStats {
    pub tracks: usize,
    pub clips: usize,
    pub effects: usize,
}
