//! The chunk-scoped dependency projection: WHAT the pixels of a chunk
//! depend on.
//!
//! # The completeness argument
//!
//! The evaluator is `EvaluationEngine::evaluate(&ProjectState, &FrameContext)`
//! and is pure. `FrameContext` carries
//! `(frame_index, time_ms, fps, width, height, cancellation, measurer)`.
//!
//! * `time_ms` is derived from `(frame_index, fps)` — not free.
//! * `cancellation` is not an input.
//! * `measurer` is the `FontStore` — the RESOLVED font faces.
//!
//! Therefore:
//!
//! ```text
//! pixel(frame) = f(ProjectState, frame_index, fps, width, height, font_set)
//! ```
//!
//! plus the external assets the project references, whose bytes can change
//! without any project field changing.
//!
//! This module projects `ProjectState` down to the subset that can affect
//! the chunk's frames, in a canonically ordered form, and adds the external
//! identities (assets, font files).
//!
//! # Scope rules
//!
//! * **Tracks: always all of them.** Track order, hidden and muted change
//!   the composition of EVERY chunk, so projecting only the "used" tracks
//!   would miss a reorder.
//! * **Clips: those whose display window intersects the chunk**, extended
//!   by the temporal footprint. Adjustment layers are ordinary clips with
//!   `ClipType::Adjustment`, so the same rule covers them — a
//!   full-sequence adjustment layer intersects every chunk, which is
//!   exactly right.
//! * **Transitions: those whose RENDER WINDOW intersects the chunk**, plus
//!   BOTH partner clips. A transition's pixels depend on both sides even
//!   when only one of them is otherwise in scope.
//! * **Global grading and background: always.** They are sequence-wide.
//!
//! # The transition window
//!
//! The window comes from `ner_evaluation::transition_eval::compute_transition_overlap`
//! — the evaluator's OWN contract. That function is handle-aware,
//! placement-aware (`IN`/`OUT`/`BETWEEN`), alignment-aware and reports
//! `RenderWindowStatus::Unrenderable` for a transition that cannot render
//! (missing partner, insufficient handles). A hand-rolled window would
//! mis-scope edge transitions; this one cannot drift from the renderer.

use std::collections::{BTreeMap, HashMap};

use ner_evaluation::transition_eval::{compute_transition_overlap, RenderWindowStatus};
use serde::{Deserialize, Serialize};

use crate::canonical::CanonicalWriter;
use crate::error::PreviewError;
use crate::time::FrameRange;

/// A content fingerprint for an external asset.
///
/// `MediaAsset.asset_ref` is `asset://sha256:<hex>` computed at IMPORT time
/// (`octavius-core/src/model.rs`). It does NOT change when the file is
/// overwritten in place, so it alone cannot detect the "source file changed
/// outside the editor" case. This fingerprint therefore combines:
///
/// * the import-time sha256, when the asset is content-addressed, AND
/// * the file's current `(size, mtime)`, which DOES change on overwrite.
///
/// Re-hashing every file on every keystroke would be absurd; the cheap
/// detector fires first and the sha256 is re-verified when it does.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AssetFingerprint {
    /// The import-time content hash, when the asset is content-addressed.
    pub import_sha256: Option<String>,
    /// The file size in bytes at fingerprint time.
    pub size_bytes: u64,
    /// The file modification time in unix milliseconds at fingerprint time.
    pub mtime_unix_ms: u64,
}

impl AssetFingerprint {
    /// A fingerprint for an asset with no resolvable file.
    pub fn unknown() -> Self {
        Self::default()
    }

    pub fn write(&self, w: &mut CanonicalWriter) {
        w.opt_str(self.import_sha256.as_deref());
        w.u64(self.size_bytes);
        w.u64(self.mtime_unix_ms);
    }
}

/// The identity of the font files that were ACTUALLY used to measure and
/// rasterize text — not the family names the user asked for.
///
/// A replaced font file changes glyph rasterization without changing any
/// project field, so the content hash of each resolved file must be in the
/// key.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FontIdentity {
    /// The resolved faces, sorted.
    pub faces: Vec<String>,
    /// The SHA-256 of each resolved font FILE, in the same order as `faces`.
    pub file_sha256: Vec<String>,
    /// A hash of the fallback font set that was actually available.
    pub fallback_set_hash: String,
}

impl FontIdentity {
    /// An empty identity (no fonts resolved).
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn write(&self, w: &mut CanonicalWriter) {
        w.u64(self.faces.len() as u64);
        for face in &self.faces {
            w.str(face);
        }
        w.u64(self.file_sha256.len() as u64);
        for hash in &self.file_sha256 {
            w.str(hash);
        }
        w.str(&self.fallback_set_hash);
    }
}

/// How many neighbouring frames a chunk's content may read.
///
/// Most effects are frame-local. Temporal effects (motion blur, frame
/// interpolation, temporal denoise) read neighbours. The registry does not
/// declare this today, so the projection takes it as an explicit input and
/// the caller supplies the CONSERVATIVE value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TemporalFootprint {
    /// Frames read BEFORE the chunk.
    pub before: i64,
    /// Frames read AFTER the chunk.
    pub after: i64,
}

impl TemporalFootprint {
    /// A frame-local footprint.
    pub fn frame_local() -> Self {
        Self::default()
    }

    /// A footprint that covers the whole sequence.
    ///
    /// The conservative answer for a node whose footprint is unknown: it
    /// drags every clip into every chunk, so an edit anywhere invalidates
    /// everything. Correct, if slow.
    pub fn sequence_scope() -> Self {
        Self {
            before: i64::MAX / 4,
            after: i64::MAX / 4,
        }
    }
}

/// The external asset identities referenced by a chunk.
#[derive(Debug, Clone, Default)]
pub struct AssetIdentityIndex {
    entries: BTreeMap<String, AssetFingerprint>,
}

impl AssetIdentityIndex {
    /// An empty index.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Build an index from `(src, fingerprint)` pairs.
    pub fn from_pairs(pairs: impl IntoIterator<Item = (String, AssetFingerprint)>) -> Self {
        Self {
            entries: pairs.into_iter().collect(),
        }
    }

    /// The fingerprint for a source path, if known.
    pub fn get(&self, src: &str) -> Option<&AssetFingerprint> {
        self.entries.get(src)
    }

    /// Insert or replace a fingerprint.
    pub fn insert(&mut self, src: String, fingerprint: AssetFingerprint) {
        self.entries.insert(src, fingerprint);
    }

    /// The number of tracked assets.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when nothing is tracked.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// The chunk-scoped projection of the evaluation input.
#[derive(Debug, Clone)]
pub struct ChunkProjection {
    pub frames: FrameRange,
    /// The time window the chunk covers, extended by the temporal footprint.
    pub time_window_ms: (f64, f64),
    pub fps: f64,
    pub width: u32,
    pub height: u32,
    pub background: ner_protocol::snapshot::Background,
    pub tracks: Vec<TrackProjection>,
    pub clips: Vec<ClipProjection>,
    pub transitions: Vec<TransitionProjection>,
    /// clip id → property → track. Sorted, because the source is a
    /// `HashMap<HashMap<..>>`.
    pub keyframe_tracks: BTreeMap<String, BTreeMap<String, KeyframeProjection>>,
    pub global_grading: ner_protocol::snapshot::GlobalGrading,
    pub fonts: Vec<ner_protocol::snapshot::Font>,
    pub assets: AssetIdentityIndex,
    pub temporal_footprint: TemporalFootprint,
}

/// A track, projected.
#[derive(Debug, Clone)]
pub struct TrackProjection {
    pub id: String,
    pub track_type: String,
    pub order: u32,
    pub muted: bool,
    pub hidden: bool,
    pub clip_ids: Vec<String>,
}

/// A clip, projected.
#[derive(Debug, Clone)]
pub struct ClipProjection {
    pub id: String,
    pub clip_type: ner_snapshot::ClipType,
    pub track_id: String,
    pub display_from: f64,
    pub display_to: f64,
    pub trim_from: f64,
    pub trim_to: f64,
    pub transform: ner_protocol::snapshot::Transform,
    pub details: HashMap<String, serde_json::Value>,
    pub effects: Vec<ner_protocol::snapshot::Effect>,
    pub keyframe_ids: Vec<String>,
    pub source_fps: Option<f64>,
    pub source_duration: Option<f64>,
    pub is_merged: bool,
    pub merged_clip_ids: Vec<String>,
    pub colormatte_color: Option<[u8; 4]>,
    /// The source path (`details["src"]`), used to look up the asset
    /// fingerprint.
    pub source_path: Option<String>,
}

/// A transition, projected.
#[derive(Debug, Clone)]
pub struct TransitionProjection {
    pub id: String,
    pub kind: String,
    pub outgoing_clip_id: String,
    pub incoming_clip_id: Option<String>,
    pub duration_ms: f64,
    pub easing: String,
    pub params: HashMap<String, f64>,
    pub resolved_controls: HashMap<String, f64>,
    pub alignment: String,
    pub placement: ner_snapshot::TransitionPlacement,
}

/// A keyframe track, projected.
#[derive(Debug, Clone)]
pub struct KeyframeProjection {
    pub property: String,
    pub default_value: f64,
    pub keyframes: Vec<KeyframeProjectionEntry>,
}

/// One keyframe, projected.
#[derive(Debug, Clone)]
pub struct KeyframeProjectionEntry {
    pub time: f64,
    pub value: f64,
    pub interpolation: String,
    pub out_handle: Option<[f64; 2]>,
    pub in_handle: Option<[f64; 2]>,
    pub preset_id: Option<String>,
    pub preset_params: BTreeMap<String, f64>,
}

/// Build the chunk-scoped projection.
pub fn project_chunk(
    state: &ner_snapshot::ProjectState,
    frames: FrameRange,
    fps: f64,
    assets: AssetIdentityIndex,
    footprint: TemporalFootprint,
) -> Result<ChunkProjection, PreviewError> {
    let window_start_ms =
        crate::time::time_of_frame(frames.start_inclusive.saturating_sub(footprint.before), fps);
    let window_end_ms =
        crate::time::time_of_frame(frames.end_exclusive.saturating_add(footprint.after), fps);

    // 1. Clips whose display window intersects the (footprint-extended)
    //    window.
    let mut clips: Vec<ClipProjection> = state
        .clips
        .iter()
        .filter(|c| c.display.to > window_start_ms && c.display.from < window_end_ms)
        .map(project_clip)
        .collect();

    let clip_ids_in_chunk: std::collections::HashSet<&str> =
        clips.iter().map(|c| c.id.as_str()).collect();

    // 2. Every track: clip_ids is scoped to clips intersecting this chunk,
    //    so adding/editing clips elsewhere on the timeline does not invalidate
    //    unaffected chunks.
    let mut tracks: Vec<TrackProjection> = state
        .tracks
        .iter()
        .map(|t| TrackProjection {
            id: t.id.clone(),
            track_type: t.track_type.clone(),
            order: t.order,
            muted: t.muted,
            hidden: t.hidden,
            clip_ids: t
                .clip_ids
                .iter()
                .filter(|id| clip_ids_in_chunk.contains(id.as_str()))
                .cloned()
                .collect(),
        })
        .collect();
    tracks.sort_by(|a, b| a.id.cmp(&b.id));

    // 3. Transitions whose RENDER WINDOW intersects, plus both partners.
    let mut transitions: Vec<TransitionProjection> = Vec::new();
    for t in &state.transitions {
        let Some((w0, w1)) = transition_render_window(t, state) else {
            continue;
        };
        if w1 <= window_start_ms || w0 >= window_end_ms {
            continue;
        }
        transitions.push(TransitionProjection {
            id: t.id.clone(),
            kind: t.kind.clone(),
            outgoing_clip_id: t.outgoing_clip_id.clone(),
            incoming_clip_id: t.incoming_clip_id.clone(),
            duration_ms: t.duration_ms,
            easing: t.easing.clone(),
            params: t.params.clone(),
            resolved_controls: t.resolved_controls.clone(),
            alignment: t.alignment.clone(),
            placement: t.placement,
        });
        // Both partner clips must be in scope: the transition's pixels
        // depend on them even when only one is otherwise in the chunk.
        for partner in [
            Some(t.outgoing_clip_id.as_str()),
            t.incoming_clip_id.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            if clips.iter().any(|c| c.id == partner) {
                continue;
            }
            if let Some(clip) = state.clips.iter().find(|c| c.id == partner) {
                clips.push(project_clip(clip));
            }
        }
    }
    transitions.sort_by(|a, b| a.id.cmp(&b.id));
    clips.sort_by(|a, b| a.id.cmp(&b.id));

    // 4. Keyframe tracks for the in-scope clips only.
    let mut keyframe_tracks: BTreeMap<String, BTreeMap<String, KeyframeProjection>> =
        BTreeMap::new();
    for clip in &clips {
        let Some(properties) = state.keyframe_tracks.get(&clip.id) else {
            continue;
        };
        let mut by_property: BTreeMap<String, KeyframeProjection> = BTreeMap::new();
        for (property, track) in properties {
            by_property.insert(
                property.clone(),
                KeyframeProjection {
                    property: track.property.clone(),
                    default_value: track.default_value,
                    keyframes: track
                        .keyframes
                        .iter()
                        .map(|k| KeyframeProjectionEntry {
                            time: k.time,
                            value: k.value,
                            interpolation: k.interpolation.clone(),
                            out_handle: k.out_handle,
                            in_handle: k.in_handle,
                            preset_id: k.preset_id.clone(),
                            preset_params: k
                                .preset_params
                                .iter()
                                .flatten()
                                .map(|(pk, pv)| (pk.clone(), *pv))
                                .collect(),
                        })
                        .collect(),
                },
            );
        }
        keyframe_tracks.insert(clip.id.clone(), by_property);
    }

    Ok(ChunkProjection {
        frames,
        time_window_ms: (window_start_ms, window_end_ms),
        fps,
        width: state.width,
        height: state.height,
        background: state.background.clone(),
        tracks,
        clips,
        transitions,
        keyframe_tracks,
        global_grading: state.global_grading.clone(),
        // The RESOLVED font catalog the renderer will use: each entry is
        // `Font { name, post_script_name, url }` and `url` carries the
        // runtime content hash of the font FILE
        // (`runtime://sha256:<hex>`), which is what turns a replaced font
        // file into a new key. A same-path in-place overwrite made outside
        // the editor is NOT detected for fonts (no stat probe); this is the
        // honest boundary of media fingerprints too.
        fonts: state.fonts.clone(),
        assets,
        temporal_footprint: footprint,
    })
}

fn project_clip(clip: &ner_snapshot::Clip) -> ClipProjection {
    let source_path = clip
        .details
        .get("src")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    ClipProjection {
        id: clip.id.clone(),
        clip_type: clip.clip_type.clone(),
        track_id: clip.track_id.clone(),
        display_from: clip.display.from,
        display_to: clip.display.to,
        trim_from: clip.trim.from,
        trim_to: clip.trim.to,
        transform: clip.transform.clone(),
        details: clip.details.clone(),
        effects: clip.effects.clone(),
        keyframe_ids: clip.keyframe_ids.clone(),
        source_fps: clip.source_fps,
        source_duration: clip.source_duration,
        is_merged: clip.is_merged,
        merged_clip_ids: clip.merged_clip_data.iter().map(|m| m.id.clone()).collect(),
        colormatte_color: clip.colormatte_color,
        source_path,
    }
}

/// The window in which a transition AFFECTS PIXELS.
///
/// Uses the evaluator's own contract so the dependency window is exactly
/// the render window, with handle clamping, placement, alignment and
/// missing-partner outcomes all handled by the canonical code.
///
/// An `Unrenderable` transition (missing partner, insufficient handles)
/// affects no pixels — it must not drag clips into any chunk.
pub fn transition_render_window(
    transition: &ner_snapshot::Transition,
    state: &ner_snapshot::ProjectState,
) -> Option<(f64, f64)> {
    let outgoing = state
        .clips
        .iter()
        .find(|c| c.id == transition.outgoing_clip_id);
    let incoming = transition
        .incoming_clip_id
        .as_ref()
        .and_then(|id| state.clips.iter().find(|c| &c.id == id));

    let overlap = compute_transition_overlap(transition, outgoing, incoming);

    match overlap.render_window.status {
        RenderWindowStatus::Renderable => {
            Some((overlap.render_window.start, overlap.render_window.end))
        }
        _ => None,
    }
}

impl ChunkProjection {
    /// Write the canonical bytes of the projection.
    ///
    /// Every unordered collection is sorted at the boundary. The clip list,
    /// the transition list and the track list are sorted by id; the keyframe
    /// maps are `BTreeMap`s; the detail/effect/transition parameter maps
    /// are sorted here.
    pub fn write_canonical(&self, w: &mut CanonicalWriter) -> Result<(), PreviewError> {
        // Frame grid + geometry.
        w.u64(self.width as u64);
        w.u64(self.height as u64);
        w.f64(self.fps)?;
        w.i64(self.frames.start_inclusive);
        w.i64(self.frames.end_exclusive);
        w.f64(self.time_window_ms.0)?;
        w.f64(self.time_window_ms.1)?;
        w.i64(self.temporal_footprint.before);
        w.i64(self.temporal_footprint.after);

        // Background + global grading (both sequence-wide).
        w.json(&serde_json::to_value(&self.background).unwrap_or(serde_json::Value::Null))?;
        w.json(&serde_json::to_value(&self.global_grading).unwrap_or(serde_json::Value::Null))?;

        // Tracks.
        w.tag(0x40);
        w.u64(self.tracks.len() as u64);
        for t in &self.tracks {
            w.tag(0x41);
            w.str(&t.id);
            w.str(&t.track_type);
            w.u64(t.order as u64);
            w.bool(t.muted);
            w.bool(t.hidden);
            w.u64(t.clip_ids.len() as u64);
            for id in &t.clip_ids {
                w.str(id);
            }
        }

        // Clips.
        w.tag(0x42);
        w.u64(self.clips.len() as u64);
        for c in &self.clips {
            w.tag(0x43);
            w.str(&c.id);
            w.tag(clip_type_code(&c.clip_type));
            w.str(&c.track_id);
            w.f64(c.display_from)?;
            w.f64(c.display_to)?;
            w.f64(c.trim_from)?;
            w.f64(c.trim_to)?;
            w.f64(c.transform.x)?;
            w.f64(c.transform.y)?;
            w.f64(c.transform.scale_x)?;
            w.f64(c.transform.scale_y)?;
            w.f64(c.transform.rotate)?;
            w.f64(c.transform.opacity)?;
            w.bool(c.transform.flip_x);
            w.bool(c.transform.flip_y);
            w.f64(c.transform.anchor_x)?;
            w.f64(c.transform.anchor_y)?;
            w.f64(c.source_fps.unwrap_or(0.0))?;
            w.f64(c.source_duration.unwrap_or(0.0))?;
            w.bool(c.is_merged);
            w.u64(c.merged_clip_ids.len() as u64);
            for id in &c.merged_clip_ids {
                w.str(id);
            }
            match c.colormatte_color {
                Some(rgba) => {
                    w.tag(0x01);
                    w.bytes(&rgba);
                }
                None => {
                    w.tag(0x00);
                }
            }
            // The external asset identity of this clip's source.
            let fingerprint = c
                .source_path
                .as_deref()
                .and_then(|src| self.assets.get(src))
                .cloned()
                .unwrap_or_default();
            w.opt_str(c.source_path.as_deref());
            fingerprint.write(w);
            // The clip's own details (canonical JSON, sorted keys).
            w.json_map(&c.details)?;
            // Effects — the ORDER is the stack order, so it is preserved.
            w.tag(0x32);
            w.u64(c.effects.len() as u64);
            for e in &c.effects {
                w.str(&e.id);
                w.str(&e.kind);
                w.bool(e.enabled);
                w.json_map(&e.params)?;
            }
            // Keyframe track ids.
            w.tag(0x34);
            w.u64(c.keyframe_ids.len() as u64);
            for id in &c.keyframe_ids {
                w.str(id);
            }
        }

        // Transitions.
        w.tag(0x44);
        w.u64(self.transitions.len() as u64);
        for t in &self.transitions {
            w.tag(0x45);
            w.str(&t.id);
            w.str(&t.kind);
            w.str(&t.outgoing_clip_id);
            w.opt_str(t.incoming_clip_id.as_deref());
            w.f64(t.duration_ms)?;
            w.str(&t.easing);
            w.str(&t.alignment);
            w.tag(placement_code(&t.placement));
            w.f64_map(&t.params)?;
            w.f64_map(&t.resolved_controls)?;
        }

        // Keyframe tracks.
        w.tag(0x46);
        w.u64(self.keyframe_tracks.len() as u64);
        for (clip_id, properties) in &self.keyframe_tracks {
            w.str(clip_id);
            w.u64(properties.len() as u64);
            for (property, track) in properties {
                w.str(property);
                w.f64(track.default_value)?;
                w.u64(track.keyframes.len() as u64);
                for k in &track.keyframes {
                    w.f64(k.time)?;
                    w.f64(k.value)?;
                    w.str(&k.interpolation);
                    write_handle(w, k.out_handle);
                    write_handle(w, k.in_handle);
                    w.opt_str(k.preset_id.as_deref());
                    w.str_map(
                        &k.preset_params
                            .iter()
                            .map(|(pk, pv)| (pk.clone(), format!("{pv:?}")))
                            .collect::<Vec<_>>(),
                    );
                }
            }
        }

        // Fonts — the RESOLVED catalog entries, whose `url` carries the
        // font file's content hash (`runtime://sha256:<hex>`).
        w.tag(0x47);
        let mut fonts: Vec<&ner_protocol::snapshot::Font> = self.fonts.iter().collect();
        fonts.sort_by(|a, b| {
            (a.name.as_str(), a.post_script_name.as_str())
                .cmp(&(b.name.as_str(), b.post_script_name.as_str()))
        });
        w.u64(fonts.len() as u64);
        for font in fonts {
            w.str(&font.name);
            w.str(&font.post_script_name);
            w.opt_str(font.url.as_deref());
        }

        Ok(())
    }
}

fn write_handle(w: &mut CanonicalWriter, handle: Option<[f64; 2]>) {
    match handle {
        Some(h) => {
            w.tag(0x01);
            let _ = w.f64(h[0]);
            let _ = w.f64(h[1]);
        }
        None => {
            w.tag(0x00);
        }
    }
}

/// An explicit, stable code per clip type.
pub fn clip_type_code(clip_type: &ner_snapshot::ClipType) -> u8 {
    use ner_snapshot::ClipType::*;
    match clip_type {
        Video => 0,
        Image => 1,
        Text => 2,
        Caption => 3,
        Audio => 4,
        Adjustment => 5,
        ColorMatte => 6,
        Merged => 7,
        Shape => 8,
        MotionGraphic => 9,
        Illustration => 10,
        Overlay => 11,
    }
}

/// An explicit, stable code per transition placement.
pub fn placement_code(placement: &ner_snapshot::TransitionPlacement) -> u8 {
    use ner_snapshot::TransitionPlacement::*;
    match placement {
        In => 0,
        Out => 1,
        Between => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_type_codes_are_distinct() {
        use ner_snapshot::ClipType::*;
        let all = [
            Video,
            Image,
            Text,
            Caption,
            Audio,
            Adjustment,
            ColorMatte,
            Merged,
            Shape,
            MotionGraphic,
            Illustration,
            Overlay,
        ];
        let mut codes: Vec<u8> = all.iter().map(clip_type_code).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), all.len(), "clip type codes must be unique");
    }

    #[test]
    fn adding_clip_outside_chunk_preserves_dependency_hash() {
        let track = ner_snapshot::Track {
            id: "track-1".into(),
            track_type: "video".into(),
            order: 0,
            muted: false,
            hidden: false,
            clip_ids: vec!["clip-1".into()],
            solo: false,
            effects: vec![],
        };
        let clip1 = ner_snapshot::Clip {
            id: "clip-1".into(),
            name: "Clip 1".into(),
            clip_type: ner_snapshot::ClipType::Video,
            track_id: "track-1".into(),
            display: ner_protocol::snapshot::TimeRange {
                from: 0.0,
                to: 1000.0,
            },
            trim: ner_protocol::snapshot::TimeRange {
                from: 0.0,
                to: 1000.0,
            },
            transform: ner_protocol::snapshot::Transform::default(),
            details: HashMap::new(),
            effects: Vec::new(),
            keyframe_ids: Vec::new(),
            source_fps: Some(30.0),
            source_duration: Some(1000.0),
            is_merged: false,
            merged_clip_data: Vec::new(),
            colormatte_color: None,
        };
        let mut state = ner_snapshot::ProjectState {
            width: 1920,
            height: 1080,
            fps: 30.0,
            total_frames: 300,
            duration_ms: 10000.0,
            background: ner_protocol::snapshot::Background::default(),
            global_grading: ner_protocol::snapshot::GlobalGrading::default(),
            tracks: vec![track.clone()],
            clips: vec![clip1.clone()],
            transitions: Vec::new(),
            keyframe_tracks: HashMap::new(),
            fonts: Vec::new(),
        };

        let chunk = FrameRange::new(0, 60);
        let proj1 = project_chunk(
            &state,
            chunk,
            30.0,
            AssetIdentityIndex::empty(),
            TemporalFootprint::frame_local(),
        )
        .unwrap();
        let mut w1 = CanonicalWriter::new();
        proj1.write_canonical(&mut w1).unwrap();
        let hash1 = crate::canonical::sha256_hex(w1.as_slice());

        // Now add clip-2 at 10000ms..12000ms (frames 300..360, far outside chunk 0..60).
        let clip2 = ner_snapshot::Clip {
            id: "clip-2".into(),
            name: "Clip 2".into(),
            clip_type: ner_snapshot::ClipType::Video,
            track_id: "track-1".into(),
            display: ner_protocol::snapshot::TimeRange {
                from: 10000.0,
                to: 12000.0,
            },
            trim: ner_protocol::snapshot::TimeRange {
                from: 0.0,
                to: 2000.0,
            },
            transform: ner_protocol::snapshot::Transform::default(),
            details: HashMap::new(),
            effects: Vec::new(),
            keyframe_ids: Vec::new(),
            source_fps: Some(30.0),
            source_duration: Some(2000.0),
            is_merged: false,
            merged_clip_data: Vec::new(),
            colormatte_color: None,
        };
        state.tracks[0].clip_ids.push("clip-2".into());
        state.clips.push(clip2);

        let proj2 = project_chunk(
            &state,
            chunk,
            30.0,
            AssetIdentityIndex::empty(),
            TemporalFootprint::frame_local(),
        )
        .unwrap();
        let mut w2 = CanonicalWriter::new();
        proj2.write_canonical(&mut w2).unwrap();
        let hash2 = crate::canonical::sha256_hex(w2.as_slice());

        assert_eq!(
            hash1, hash2,
            "Adding a clip outside chunk 0..60 must not alter chunk 0..60 dependency hash"
        );
    }

    #[test]
    fn placement_codes_are_distinct() {
        use ner_snapshot::TransitionPlacement::*;
        let codes = [
            placement_code(&In),
            placement_code(&Out),
            placement_code(&Between),
        ];
        let mut sorted = codes.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), 3);
    }
}
