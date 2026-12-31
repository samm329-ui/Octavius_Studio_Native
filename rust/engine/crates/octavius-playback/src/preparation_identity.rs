//! Immutable inputs to a prepared PCM window.
//!
//! This model is deliberately not connected to the live cancellation or
//! adoption paths yet. A source version must come from a content-aware asset
//! owner. A pathname or modification time alone is not a content version.

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PreparationIdentity {
    pub session_incarnation: u64,
    pub clip_id: String,
    pub source: SourceVersion,
    pub render_inputs: RenderInputs,
    pub mapping: WindowMapping,
    pub pcm: PcmLayout,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SourceVersion {
    pub asset_id: String,
    /// Content digest supplied by the asset owner after resolving the source.
    pub content_digest: [u8; 32],
    pub stream_index: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RenderInputs(Vec<u8>);

impl RenderInputs {
    /// The caller supplies the complete resolved PCM-affecting configuration,
    /// including ordered effects, gain, fades and processing version. Object
    /// keys are normalized recursively; array order remains significant.
    pub(crate) fn from_resolved(value: &serde_json::Value) -> Self {
        fn canonical(value: &serde_json::Value) -> serde_json::Value {
            match value {
                serde_json::Value::Object(map) => {
                    let mut entries: Vec<_> = map.iter().collect();
                    entries.sort_by(|a, b| a.0.cmp(b.0));
                    serde_json::Value::Object(entries.into_iter()
                        .map(|(key, val)| (key.clone(), canonical(val))).collect())
                }
                serde_json::Value::Array(items) =>
                    serde_json::Value::Array(items.iter().map(canonical).collect()),
                other => other.clone(),
            }
        }
        Self(serde_json::to_vec(&canonical(value)).expect("JSON value is serializable"))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WindowMapping {
    pub window_index: usize,
    /// Half-open frame intervals, in the resolved session sample rate.
    pub timeline_start: u64,
    pub timeline_end: u64,
    pub source_start: u64,
    pub source_end: u64,
    pub decode_start: u64,
    pub decode_end: u64,
    /// Version of the source/timeline rounding and slicing convention.
    pub mapping_version: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PcmLayout {
    pub sample_rate: u32,
    pub channel_layout: String,
    pub representation: String,
    pub expected_frames: u64,
    /// Includes resampler algorithm and configuration affecting samples.
    pub resampler: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PreparationOperation {
    ClockRealignment,
    AcceptedSeek,
    AudioEdit,
    SessionReplacement,
}

impl PreparationOperation {
    /// Only an explicitly classified clock realignment may preserve the
    /// preparation epoch. Playback ownership is validated independently.
    pub(crate) fn invalidates_preparation(self) -> bool {
        !matches!(self, Self::ClockRealignment)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PreparationTicket {
    pub epoch: u64,
    pub identity: PreparationIdentity,
}

impl PreparationTicket {
    pub(crate) fn is_preparation_valid(&self, epoch: u64, identity: &PreparationIdentity) -> bool {
        self.epoch == epoch && &self.identity == identity
    }
}

/// A retained window does not by itself authorize playback. The caller must
/// evaluate this under the same synchronization boundary as adoption.
pub(crate) fn can_adopt(
    ticket: &PreparationTicket,
    epoch: u64,
    identity: &PreparationIdentity,
    playback_owner: u64,
    expected_owner: u64,
    plan_generation: u64,
    expected_generation: u64,
    destination_source_frame: u64,
    ready_source_start: u64,
    ready_source_end: u64,
    all_required_clips_ready: bool,
) -> bool {
    ticket.is_preparation_valid(epoch, identity)
        && playback_owner == expected_owner
        && plan_generation == expected_generation
        && ready_source_start <= destination_source_frame
        && destination_source_frame < ready_source_end
        && all_required_clips_ready
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::{mpsc, Arc, Mutex};

    fn identity() -> PreparationIdentity {
        PreparationIdentity {
            session_incarnation: 1,
            clip_id: "clip".into(),
            source: SourceVersion {
                asset_id: "asset".into(), content_digest: [1; 32], stream_index: 0,
            },
            render_inputs: RenderInputs::from_resolved(&json!({
                "gain": 0.8, "fade_in_ms": 100, "fade_out_ms": 200,
                "effects": [{"kind": "eq", "gain": 2}], "processor_version": 1
            })),
            mapping: WindowMapping {
                window_index: 13, timeline_start: 65_000, timeline_end: 70_000,
                source_start: 10_000, source_end: 15_000,
                decode_start: 9_900, decode_end: 15_100, mapping_version: 1,
            },
            pcm: PcmLayout {
                sample_rate: 48_000, channel_layout: "stereo".into(),
                representation: "f32-planar".into(), expected_frames: 240_000,
                resampler: "resolved-config-v1".into(),
            },
        }
    }

    fn ticket() -> PreparationTicket {
        PreparationTicket { epoch: 7, identity: identity() }
    }

    #[test]
    fn preparation_identity_rejects_content_render_mapping_and_format_changes() {
        let ticket = ticket();
        let original = identity();
        let mut variants = Vec::new();
        let mut changed = original.clone();
        // The asset ID (and therefore its path) is unchanged.
        changed.source.content_digest = [2; 32];
        variants.push(changed);
        for inputs in [
            json!({"gain": 0.7, "fade_in_ms": 100, "fade_out_ms": 200, "effects": [{"kind": "eq", "gain": 2}], "processor_version": 1}),
            json!({"gain": 0.8, "fade_in_ms": 101, "fade_out_ms": 200, "effects": [{"kind": "eq", "gain": 2}], "processor_version": 1}),
            json!({"gain": 0.8, "fade_in_ms": 100, "fade_out_ms": 200, "effects": [{"kind": "eq", "gain": 3}], "processor_version": 1}),
            json!({"gain": 0.8, "fade_in_ms": 100, "fade_out_ms": 200, "effects": [{"kind": "eq", "gain": 2}], "processor_version": 2}),
        ] {
            let mut changed = original.clone();
            changed.render_inputs = RenderInputs::from_resolved(&inputs);
            variants.push(changed);
        }
        let mut changed = original.clone();
        changed.mapping.source_start += 1;
        variants.push(changed);
        let mut changed = original.clone();
        changed.pcm.resampler = "resolved-config-v2".into();
        variants.push(changed);
        let mut changed = original.clone();
        changed.pcm.expected_frames -= 1;
        variants.push(changed);
        let mut changed = original.clone();
        changed.session_incarnation += 1;
        variants.push(changed);
        assert!(ticket.is_preparation_valid(7, &original));
        for changed in variants {
            assert!(!ticket.is_preparation_valid(7, &changed));
        }
    }

    #[test]
    fn preparation_identity_canonicalizes_objects_but_preserves_effect_order() {
        assert_eq!(RenderInputs::from_resolved(&json!({"a": {"x": 1, "y": 2}, "b": 3})),
            RenderInputs::from_resolved(&json!({"b": 3, "a": {"y": 2, "x": 1}})));
        assert_ne!(RenderInputs::from_resolved(&json!({"effects": [1, 2]})),
            RenderInputs::from_resolved(&json!({"effects": [2, 1]})));
    }

    #[test]
    fn preparation_identity_classifies_realignment_and_genuine_invalidation() {
        let ticket = ticket();
        let mut epoch = ticket.epoch;
        for op in [PreparationOperation::ClockRealignment, PreparationOperation::ClockRealignment] {
            if op.invalidates_preparation() { epoch += 1; }
        }
        assert!(ticket.is_preparation_valid(epoch, &identity()));
        for op in [PreparationOperation::AcceptedSeek, PreparationOperation::AudioEdit,
            PreparationOperation::SessionReplacement] {
            assert!(op.invalidates_preparation());
            assert!(!ticket.is_preparation_valid(epoch + 1, &identity()));
        }
    }

    #[test]
    fn preparation_identity_retention_does_not_authorize_adoption() {
        let ticket = ticket();
        let id = identity();
        assert!(ticket.is_preparation_valid(7, &id));
        let check = |owner, gen, dest, ready| can_adopt(
            &ticket, 7, &id, owner, 4, gen, 9, dest, 100, 200, ready);
        assert!(check(4, 9, 150, true));
        assert!(!check(3, 9, 150, true));
        assert!(!check(4, 8, 150, true));
        assert!(!check(4, 9, 200, true));
        // A second overlapping clip is not ready.
        assert!(!check(4, 9, 150, false));
    }

    #[test]
    fn preparation_identity_publication_invalidation_lock_orderings() {
        // Contract model only. The production registry is not wired to this
        // model yet. Force both orders, including invalidation after publish.
        struct Registry { epoch: u64, retained: Option<PreparationTicket> }
        for invalidate_first in [false, true] {
            let registry = Arc::new(Mutex::new(Registry { epoch: 7, retained: None }));
            let (start_tx, start_rx) = mpsc::channel();
            let (done_tx, done_rx) = mpsc::channel();
            let edit_registry = Arc::clone(&registry);
            let edit = std::thread::spawn(move || {
                start_rx.recv().unwrap();
                let mut state = edit_registry.lock().unwrap();
                state.epoch += 1;
                state.retained = None;
                done_tx.send(()).unwrap();
            });
            if invalidate_first {
                start_tx.send(()).unwrap();
                done_rx.recv().unwrap();
            }
            {
                let mut state = registry.lock().unwrap();
                let ticket = ticket();
                if ticket.is_preparation_valid(state.epoch, &identity()) {
                    state.retained = Some(ticket);
                }
                assert_eq!(state.retained.is_some(), !invalidate_first);
                if !invalidate_first { start_tx.send(()).unwrap(); }
            }
            if !invalidate_first { done_rx.recv().unwrap(); }
            edit.join().unwrap();
            assert!(registry.lock().unwrap().retained.is_none());
        }
    }
}
