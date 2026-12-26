//! Bounded reuse of evaluated media clips across revisions.
//! Transitions, merged clips and text use the reference path.

use std::collections::{BTreeMap, HashMap};
use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use ner_snapshot::{Clip, ClipType, ProjectState, Track, TypedKeyValue};

use crate::types::{EvaluatedClip, FrameContext};

const MAX_ENTRIES: usize = 128;
const MAX_INPUT_BYTES: usize = 32 * 1024;
const MAX_ESTIMATED_BYTES: usize = 8 * 1024 * 1024;

fn finite_typed_value(value: &TypedKeyValue) -> bool {
    match value {
        TypedKeyValue::Number(n) => n.is_finite(),
        TypedKeyValue::Vec2(v) => v.iter().all(|n| n.is_finite()),
        TypedKeyValue::Vec3(v) => v.iter().all(|n| n.is_finite()),
        TypedKeyValue::Color(v) => v.iter().all(|n| n.is_finite()),
        TypedKeyValue::Curve(v) => v.len() <= 512 && v.iter().flatten().all(|n| n.is_finite()),
        TypedKeyValue::Path(v) => {
            v.len() <= 512
                && v.iter().all(|p| {
                    p.x.is_finite()
                        && p.y.is_finite()
                        && p.in_handle.iter().flatten().all(|n| n.is_finite())
                        && p.out_handle.iter().flatten().all(|n| n.is_finite())
                })
        }
        TypedKeyValue::Bool(_)
        | TypedKeyValue::Choice(_)
        | TypedKeyValue::Text(_)
        | TypedKeyValue::Unknown(_) => true,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Sample {
    time: u64,
    fps: u64,
    frame: u64,
    width: u32,
    height: u32,
}

impl From<&FrameContext> for Sample {
    fn from(ctx: &FrameContext) -> Self {
        Self {
            time: ctx.time_ms.to_bits(),
            fps: ctx.fps.to_bits(),
            frame: ctx.frame_index,
            width: ctx.width,
            height: ctx.height,
        }
    }
}

struct Entry {
    revision: u64,
    session: Option<u64>,
    sample: Sample,
    inputs: Arc<[u8]>,
    result: EvaluatedClip,
    used: u64,
    estimated_bytes: usize,
}

#[derive(Default)]
struct Cache {
    entries: HashMap<String, Entry>,
    tick: u64,
    hits: u64,
    bytes: usize,
}

#[derive(Default)]
pub(crate) struct ClipEvaluationCache(Mutex<Cache>);

/// Exact serialized dependency projection. Float inputs use bits so signed zero
/// and non-finite values cannot alias. Map ordering can cause misses only.
fn inputs(project: &ProjectState, clip: &Clip, track: Option<&Track>) -> Option<Arc<[u8]>> {
    struct LimitedWriter(Vec<u8>);
    impl Write for LimitedWriter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if bytes.len() > MAX_INPUT_BYTES.saturating_sub(self.0.len()) {
                return Err(io::Error::other("clip dependency projection exceeds limit"));
            }
            self.0.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    if clip.details.len() > 256
        || clip.effects.len() > 32
        || clip.effects.iter().any(|effect| effect.params.len() > 256)
    {
        return None;
    }
    let t = &clip.transform;
    let kind = match clip.clip_type {
        ClipType::Video => 0u8,
        ClipType::Image => 1,
        _ => return None,
    };
    let details: BTreeMap<_, _> = clip.details.iter().collect();
    let track = track.map(|t| (&t.id, &t.track_type, t.order, t.hidden));
    let effects: Vec<_> = clip
        .effects
        .iter()
        .map(|e| {
            let params: BTreeMap<_, _> = e.params.iter().collect();
            (&e.id, &e.kind, e.enabled, params)
        })
        .collect();
    let mut tracks = Vec::new();
    if let Some(source_tracks) = project.keyframe_tracks.get(&clip.id) {
        if source_tracks.len() > 64 {
            return None;
        }
        let mut total_keys = 0usize;
        for (property, track) in source_tracks {
            total_keys = total_keys.checked_add(track.keyframes.len())?;
            if total_keys > 512 {
                return None;
            }
            let mut keys = Vec::with_capacity(track.keyframes.len());
            for key in &track.keyframes {
                if key.preset_params.as_ref().is_some_and(|p| p.len() > 64) {
                    return None;
                }
                if key
                    .typed_value
                    .as_ref()
                    .is_some_and(|v| !finite_typed_value(v))
                {
                    return None;
                }
                let params = key.preset_params.as_ref().map(|p| {
                    p.iter()
                        .map(|(k, v)| (k, v.to_bits()))
                        .collect::<BTreeMap<_, _>>()
                });
                keys.push((
                    key.time.to_bits(),
                    key.value.to_bits(),
                    &key.interpolation,
                    key.out_handle.map(|v| v.map(f64::to_bits)),
                    key.in_handle.map(|v| v.map(f64::to_bits)),
                    &key.preset_id,
                    params,
                    &key.typed_value,
                ));
            }
            tracks.push((
                property,
                &track.property,
                track.default_value.to_bits(),
                &track.value_type_name,
                keys,
            ));
        }
        tracks.sort_by(|a, b| a.0.cmp(b.0));
    }
    let fields = (
        (&clip.id, &clip.name, &clip.track_id, kind),
        [
            clip.display.from.to_bits(),
            clip.display.to.to_bits(),
            clip.trim.from.to_bits(),
            clip.trim.to.to_bits(),
        ],
        [
            t.x.to_bits(),
            t.y.to_bits(),
            t.scale_x.to_bits(),
            t.scale_y.to_bits(),
            t.rotate.to_bits(),
            t.opacity.to_bits(),
            t.anchor_x.to_bits(),
            t.anchor_y.to_bits(),
        ],
        (
            t.flip_x,
            t.flip_y,
            clip.source_fps.map(f64::to_bits),
            clip.source_duration.map(f64::to_bits),
            clip.colormatte_color,
        ),
        (
            &details,
            &clip.keyframe_ids,
            track,
            project.width,
            project.height,
            project.fps.to_bits(),
        ),
        (effects, tracks),
    );
    let mut writer = LimitedWriter(Vec::new());
    serde_json::to_writer(&mut writer, &fields).ok()?;
    Some(writer.0.into())
}

impl ClipEvaluationCache {
    pub(crate) fn evaluate(
        &self,
        project: &ProjectState,
        clip: &Clip,
        ctx: &FrameContext,
        revision: u64,
        view: &crate::dependency_view::DependencyView,
        session: Option<u64>,
        compute: impl FnOnce() -> Option<EvaluatedClip>,
    ) -> Option<EvaluatedClip> {
        if !matches!(clip.clip_type, ClipType::Video | ClipType::Image)
            || clip.is_merged
            || !clip.merged_clip_data.is_empty()
            || !view.transitions(&clip.id).is_empty()
        {
            return compute();
        }
        // Numeric revisions are local to a project. A different project may
        // reuse both a revision and clip ID, so compare the actual projection.
        // Unsupported or oversized inputs always take the reference path.
        // A session borrows an immutable project for its entire lifetime.
        // Unbound callers still compare exact inputs across revisions.
        let bound_input = session.and_then(|identity| {
            let cache = self.0.try_lock().ok()?;
            cache.entries.get(&clip.id).filter(|entry| entry.session == Some(identity))
                .map(|entry| Arc::clone(&entry.inputs))
        });
        let Some(input) = bound_input.or_else(|| inputs(project, clip, view.track(project, &clip.track_id))) else {
            tracing::trace!(clip_id = %clip.id, revision, "clip cache bypass: unsupported dependency projection");
            return compute();
        };
        let sample = Sample::from(ctx);
        let Ok(mut cache) = self.0.try_lock() else {
            return compute();
        };
        cache.tick = cache.tick.wrapping_add(1);
        let tick = cache.tick;
        if let Some(entry) = cache.entries.get_mut(&clip.id) {
            if entry.sample == sample && entry.session == session && entry.inputs == input {
                entry.revision = revision;
                entry.used = tick;
                let result = entry.result.clone();
                cache.hits += 1;
                return Some(result);
            }
        }
        drop(cache);
        let result = compute()?;
        let estimate = input
            .len()
            .saturating_mul(4)
            .saturating_add(2048)
            .saturating_add(
                result
                    .effects
                    .len()
                    .saturating_mul(std::mem::size_of::<crate::types::EvaluatedEffect>()),
            );
        if estimate <= MAX_ESTIMATED_BYTES {
            let Ok(mut cache) = self.0.try_lock() else {
                return Some(result);
            };
            if let Some(old) = cache.entries.remove(&clip.id) {
                cache.bytes -= old.estimated_bytes;
            }
            while cache.entries.len() >= MAX_ENTRIES
                || cache.bytes.saturating_add(estimate) > MAX_ESTIMATED_BYTES
            {
                let Some(key) = cache
                    .entries
                    .iter()
                    .min_by_key(|(_, e)| e.used)
                    .map(|(k, _)| k.clone())
                else {
                    break;
                };
                if let Some(old) = cache.entries.remove(&key) {
                    cache.bytes -= old.estimated_bytes;
                }
            }
            cache.bytes += estimate;
            cache.entries.insert(
                clip.id.clone(),
                Entry {
                    revision,
                    session,
                    sample,
                    inputs: input,
                    result: result.clone(),
                    used: tick,
                    estimated_bytes: estimate,
                },
            );
        }
        Some(result)
    }

    #[cfg(test)]
    pub(crate) fn hits(&self) -> u64 {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).hits
    }
}
