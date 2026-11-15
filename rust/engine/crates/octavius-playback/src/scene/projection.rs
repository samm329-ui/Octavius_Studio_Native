use std::collections::HashMap;
use std::sync::Arc;

use ner_evaluation::types::{CancellationToken, EvaluatedFrame, FrameContext};
use ner_evaluation::EvaluationEngine;
use ner_protocol::snapshot::{Background, Effect, Font, GlobalGrading, TimeRange, Transform};
use ner_renderer::FontStore;
pub use ner_snapshot::ProjectState;
use ner_snapshot::{
    Clip as SnapshotClip, ClipType as SnapshotClipType, KeyframeTrack,
    MergedClipEntry as SnapshotMergedClipEntry, Track as SnapshotTrack,
    Transition as SnapshotTransition, TransitionPlacement as SnapshotPlacement,
};
use octavius_core::keyframes::canonical_keyframe_tracks;
use octavius_core::masks::{canonicalize_clip_masks, canonicalize_effect_masks};
use octavius_core::model::{
    ClipType, Project, Sequence, TrackType, TransitionAlignment, TransitionEasing,
    TransitionPlacement,
};

/// `player.tsx`: `const DEFAULT_DURATION = 10000`.
pub const DEFAULT_DURATION_MS: f64 = 10_000.0;
/// `selectFps` / `LiveEvaluationInput.fps` fallback.
pub const DEFAULT_FPS: f64 = 30.0;
/// `LiveEvaluationInput` canvas fallbacks.
pub const DEFAULT_CANVAS_W: u32 = 1920;
pub const DEFAULT_CANVAS_H: u32 = 1080;
/// `filter-active-clips.ts`: `BOUNDARY_EPSILON_MS = 0.5`.
pub const BOUNDARY_EPSILON_MS: f64 = 0.5;
/// Program-monitor raster size (16:9; cheap enough to re-render per
/// dispatch/tick, sharp enough to observe effect/transition changes).
pub const MONITOR_W: u32 = 480;
pub const MONITOR_H: u32 = 270;
/// `media-playhead.ts` / ripple rate floor.
pub const MIN_EFFECTIVE_RATE: f64 = 0.0625;

pub fn root_sequence(project: &Project) -> Option<&Sequence> {
    project.sequences.get(&project.root_sequence_id)
}

/// `selectFps`: `seq?.fps ?? 30`.
pub fn scene_fps(project: &Project) -> f64 {
    let fps = root_sequence(project).map(|s| s.fps).unwrap_or(DEFAULT_FPS);
    if fps > 0.0 {
        fps
    } else {
        DEFAULT_FPS
    }
}

pub fn scene_canvas(project: &Project) -> (u32, u32) {
    match root_sequence(project) {
        Some(s) if s.canvas.width > 0 && s.canvas.height > 0 => (s.canvas.width, s.canvas.height),
        _ => (DEFAULT_CANVAS_W, DEFAULT_CANVAS_H),
    }
}

/// `selectDuration`: `seq?.duration ?? 10000`.
pub fn select_duration_ms(project: &Project) -> f64 {
    root_sequence(project)
        .map(|s| s.duration)
        .unwrap_or(DEFAULT_DURATION_MS)
}

/// `selectNaturalEndMs`: rounded max `display.to`, `0` when empty.
pub fn natural_end_ms(project: &Project) -> f64 {
    let values: Vec<&octavius_core::model::Clip> = project.clips.values().collect();
    if values.is_empty() {
        return 0.0;
    }
    values
        .iter()
        .map(|c| c.display.to)
        .fold(0.0f64, f64::max)
        .round()
}

/// `player.tsx`: `naturalEndMs > 0 ? naturalEndMs : (duration > 0 ? duration :
/// DEFAULT_DURATION)`.
pub fn computed_duration_ms(project: &Project) -> f64 {
    let natural = natural_end_ms(project);
    if natural > 0.0 {
        return natural;
    }
    let duration = select_duration_ms(project);
    if duration > 0.0 {
        duration
    } else {
        DEFAULT_DURATION_MS
    }
}

/// Frame index for a timeline time, mirroring the preview's
/// `Math.floor((t / 1000) * fps)` seek mapping (`preview-transport.tsx`).
pub fn frame_index_at(time_ms: f64, fps: f64) -> u64 {
    ((time_ms.max(0.0) / 1000.0) * fps).floor().max(0.0) as u64
}

pub fn time_at_frame(frame: u64, fps: f64) -> f64 {
    (frame as f64 / fps.max(1e-6)) * 1000.0
}

/// The authoritative [`FrameContext`] for monitor rendering (still + live).
///
/// Layout parity with export (`ner_runtime::pipeline`): the measurer is
/// ALWAYS the font store's ab_glyph advance widths, never the heuristic
/// fallback (`clip_eval.rs` uses `HeuristicTextMeasurer` when `measurer` is
/// `None`, which re-wrapped text differently from export — the past
/// wrap-width divergence's sister bug). Text clips therefore wrap identically
/// in preview and export for the same shared project state.
pub fn monitor_frame_context(
    width: u32,
    height: u32,
    fps: f64,
    time_ms: f64,
    font_store: &Arc<FontStore>,
) -> FrameContext {
    FrameContext {
        frame_index: frame_index_at(time_ms, fps),
        time_ms,
        fps,
        width,
        height,
        cancellation: CancellationToken::new(),
        measurer: Some(Arc::clone(font_store) as _),
    }
}

// ---------------------------------------------------------------------------
// Live-project → ner ProjectState bridge
// (mirrors `LiveEvaluationInput` + the export snapshot writer's type contract)
// ---------------------------------------------------------------------------

fn snapshot_clip_type(t: &ClipType) -> Option<SnapshotClipType> {
    match t {
        ClipType::Video => Some(SnapshotClipType::Video),
        ClipType::Audio => Some(SnapshotClipType::Audio),
        ClipType::Image => Some(SnapshotClipType::Image),
        ClipType::Text => Some(SnapshotClipType::Text),
        ClipType::Caption => Some(SnapshotClipType::Caption),
        ClipType::Shape => Some(SnapshotClipType::Shape),
        ClipType::Overlay => Some(SnapshotClipType::Overlay),
        ClipType::ColorMatte => Some(SnapshotClipType::ColorMatte),
        ClipType::Adjustment => Some(SnapshotClipType::Adjustment),
        ClipType::MotionGraphic => Some(SnapshotClipType::MotionGraphic),
        // No TS export/preview rendering exists for transition-type clips.
        ClipType::Transition => None,
    }
}

fn track_type_str(t: &TrackType) -> &'static str {
    match t {
        TrackType::Video => "video",
        TrackType::Audio => "audio",
        TrackType::Text => "text",
        TrackType::Caption => "caption",
        TrackType::Overlay => "overlay",
        TrackType::MotionGraphic => "motion-graphic",
    }
}

// NOTE: `TrackGroup` is intentionally not bridged: `ner-evaluation`
// derives z-order from track `order` + clip type (`compute_z_index`); the
// TS export contract carries no group into evaluation either.

fn alignment_str(a: &TransitionAlignment) -> &'static str {
    match a {
        TransitionAlignment::Center => "center",
        TransitionAlignment::Start => "start",
        TransitionAlignment::End => "end",
    }
}

fn easing_str(e: &TransitionEasing) -> &'static str {
    match e {
        TransitionEasing::Linear => "linear",
        TransitionEasing::EaseIn => "ease-in",
        TransitionEasing::EaseOut => "ease-out",
        TransitionEasing::EaseInOut => "ease-in-out",
        TransitionEasing::EaseInOutCubic => "ease-in-out-cubic",
    }
}

pub fn details_map(clip: &octavius_core::model::Clip) -> HashMap<String, serde_json::Value> {
    clip.details
        .as_object()
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default()
}

/// Port of the one snapshot-boundary details canonicalization that live preview
/// and export must share (`render/export/snapshot-canonicalize.ts`): crop legacy
/// and percent editor units → native fractions, masks ported via
/// `octavius_core::masks::canonicalize_*` (canvas-pixel → element-local fractions
/// matching `parse_mask_bag` and `ner-evaluation`'s GPU SDF).
fn canonical_details(
    clip: &octavius_core::model::Clip,
    canvas_w: u32,
    canvas_h: u32,
) -> HashMap<String, serde_json::Value> {
    let mut d = details_map(clip);
    let src_w = d
        .get("width")
        .and_then(|v| v.as_f64())
        .filter(|v| *v > 0.0)
        .unwrap_or(canvas_w.max(1) as f64);
    let src_h = d
        .get("height")
        .and_then(|v| v.as_f64())
        .filter(|v| *v > 0.0)
        .unwrap_or(canvas_h.max(1) as f64);
    let has_new = ["cropTop", "cropRight", "cropBottom", "cropLeft"]
        .iter()
        .any(|k| d.get(*k).and_then(|v| v.as_f64()).is_some());
    if has_new {
        for k in ["cropTop", "cropRight", "cropBottom", "cropLeft"] {
            if let Some(v) = d.get(k).and_then(|v| v.as_f64()) {
                d.insert(k.to_string(), serde_json::json!(v / 100.0));
            }
        }
    } else if let Some(crop) = d.get("crop").cloned().filter(|v| v.is_object()) {
        let c = crop.as_object().unwrap();
        let x = c.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let y = c.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let w = c.get("width").and_then(|v| v.as_f64()).unwrap_or(src_w);
        let h = c.get("height").and_then(|v| v.as_f64()).unwrap_or(src_h);
        d.insert("cropTop".into(), serde_json::json!(y / src_h));
        d.insert(
            "cropRight".into(),
            serde_json::json!((src_w - (x + w)) / src_w),
        );
        d.insert(
            "cropBottom".into(),
            serde_json::json!((src_h - (y + h)) / src_h),
        );
        d.insert("cropLeft".into(), serde_json::json!(x / src_w));
        d.remove("crop");
    }
    // Masks: portrait of `render/export/mask-canonicalize.ts:canonicalizeClipMasks`.
    // Always pass `canvas_w/h` (NOT details.width/height) — mask geometry is
    // stored in canvas units regardless of source aspect (TS comment, lines
    // 19-22), so picking the wrong denominator re-scales mask/feather for
    // every non-canvas-sized source.
    let cw = canvas_w.max(1) as f64;
    let ch = canvas_h.max(1) as f64;
    let mut d_val = serde_json::Value::Object(d.clone().into_iter().collect());
    canonicalize_clip_masks(&mut d_val, cw, ch);
    let mut map: HashMap<String, serde_json::Value> = d_val
        .as_object()
        .map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default();
    for (k, v) in d {
        map.entry(k).or_insert(v);
    }
    map
}

/// Snapshot one clip's applied effects, canonicalizing effect-level masks
/// against the REAL scene canvas (masks are stored in canvas units).
/// `canonicalize_effect_masks` takes the whole params object: it rewrites
/// `effectMasks.masks[]` in place AND migrates legacy `cdlMasks` (then removes
/// the key), so no manual cdl handling is needed here.
fn snapshot_effects(
    clip: &octavius_core::model::Clip,
    canvas_w: f64,
    canvas_h: f64,
) -> Vec<Effect> {
    clip.applied_effects
        .iter()
        .map(|e| {
            let mut params_value = serde_json::Value::Object(
                e.params
                    .as_object()
                    .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                    .unwrap_or_default(),
            );
            // Effect-level masks are stored inside `params.effectMasks` (and
            // legacy `cdlMasks`). Canonicalize at the snapshot boundary to
            // keep the runtime feed identical for preview + export.
            canonicalize_effect_masks(&mut params_value, canvas_w, canvas_h);
            let params = params_value
                .as_object()
                .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                .unwrap_or_default();
            Effect {
                id: e.id.clone(),
                kind: e.kind.clone(),
                params,
                enabled: e.enabled,
            }
        })
        .collect()
}

/// Track effects: same id/kind/params/enabled mapping as clip effects, minus
/// the clip-mask canonicalization (masks are a clip-scope concern).
fn snapshot_track_effect(e: &octavius_core::model::AppliedEffect) -> Effect {
    Effect {
        id: e.id.clone(),
        kind: e.kind.clone(),
        params: e
            .params
            .as_object()
            .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default(),
        enabled: e.enabled,
    }
}

/// Live project → evaluation `ProjectState`.
///
/// One authoritative mapping (mirrors `LiveEvaluationInput` field-by-field);
/// N6/N7 consume this — they never rebuild timeline state themselves.
pub fn project_to_state(project: &Project) -> ProjectState {
    let fps = scene_fps(project);
    let (width, height) = scene_canvas(project);
    let duration_ms = computed_duration_ms(project);

    let mut tracks: Vec<SnapshotTrack> = project
        .tracks
        .values()
        .map(|t| SnapshotTrack {
            id: t.id.clone(),
            track_type: track_type_str(&t.track_type).to_string(),
            order: t.order.max(0) as u32,
            muted: t.muted,
            hidden: t.hidden,
            clip_ids: t.clip_ids.clone(),
            solo: t.solo,
            effects: t.applied_effects.iter().map(snapshot_track_effect).collect(),
        })
        .collect();
    tracks.sort_by_key(|t| t.order);

    let mut clips: Vec<SnapshotClip> = project
        .clips
        .values()
        .filter_map(|c| {
            let merged_clip_data: Vec<SnapshotMergedClipEntry> = c
                .merged_clip_data
                .as_ref()
                .map(|children| {
                    children
                        .iter()
                        .filter_map(|child| {
                            let mc_type = snapshot_clip_type(&child.clip_type)?;
                            Some(SnapshotMergedClipEntry {
                                id: child.id.clone(),
                                clip_type: mc_type,
                                display: TimeRange {
                                    from: child.display.from,
                                    to: child.display.to,
                                },
                                trim: TimeRange {
                                    from: child.trim.from,
                                    to: child.trim.to,
                                },
                                transform: Transform {
                                    x: child.transform.x,
                                    y: child.transform.y,
                                    scale_x: child.transform.scale_x,
                                    scale_y: child.transform.scale_y,
                                    rotate: child.transform.rotate,
                                    opacity: child.transform.opacity,
                                    flip_x: child.transform.flip_x,
                                    flip_y: child.transform.flip_y,
                                    anchor_x: child.transform.anchor_x,
                                    anchor_y: child.transform.anchor_y,
                                },
                                details: canonical_details(child, width, height),
                                effects: snapshot_effects(child, width as f64, height as f64),
                                keyframe_ids: child.keyframe_ids.clone(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let is_merged = c.is_merged || !merged_clip_data.is_empty();
            let clip_type = if is_merged {
                SnapshotClipType::Merged
            } else {
                snapshot_clip_type(&c.clip_type)?
            };
            let details = canonical_details(c, width, height);
            let colormatte_color = if clip_type == SnapshotClipType::ColorMatte {
                details
                    .get("color")
                    .and_then(|v| v.as_str())
                    .and_then(ner_evaluation::types::parse_hex_color)
            } else {
                None
            };
            Some(SnapshotClip {
                id: c.id.clone(),
                name: c.name.clone(),
                clip_type,
                track_id: c.track_id.clone(),
                display: TimeRange {
                    from: c.display.from,
                    to: c.display.to,
                },
                trim: TimeRange {
                    from: c.trim.from,
                    to: c.trim.to,
                },
                transform: Transform {
                    x: c.transform.x,
                    y: c.transform.y,
                    scale_x: c.transform.scale_x,
                    scale_y: c.transform.scale_y,
                    rotate: c.transform.rotate,
                    opacity: c.transform.opacity,
                    flip_x: c.transform.flip_x,
                    flip_y: c.transform.flip_y,
                    anchor_x: c.transform.anchor_x,
                    anchor_y: c.transform.anchor_y,
                },
                details,
                effects: snapshot_effects(c, width as f64, height as f64),
                keyframe_ids: c.keyframe_ids.clone(),
                source_fps: c.source_fps,
                source_duration: c.source_duration,
                is_merged,
                merged_clip_data,
                colormatte_color,
            })
        })
        .collect();
    // Deterministic paint order: TS `LiveEvaluationInput.getActiveClips`
    // sorts by `display.from`; HashMap iteration order would otherwise make
    // equal-z compositing (cross-dissolves!) flaky.
    clips.sort_by(|a, b| {
        a.display
            .from
            .partial_cmp(&b.display.from)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut transitions: Vec<SnapshotTransition> = project
        .transitions
        .values()
        .map(|t| {
            let placement = match t.placement {
                TransitionPlacement::In => SnapshotPlacement::In,
                TransitionPlacement::Out => SnapshotPlacement::Out,
                TransitionPlacement::Between => SnapshotPlacement::Between,
            };
            SnapshotTransition {
                id: t.id.clone(),
                kind: t.kind.clone(),
                outgoing_clip_id: t.outgoing_clip_id.clone(),
                incoming_clip_id: t.incoming_clip_id.clone(),
                duration_ms: t.duration_ms,
                easing: easing_str(&t.easing).to_string(),
                // The snapshot contract is numeric uniforms: encode here so a
                // colour/toggle control keeps working through evaluation and
                // both render backends (never a NaN uniform).
                params: octavius_core::transitions::encode_transition_params(&t.kind, &t.params),
                resolved_controls: octavius_core::transitions::encode_transition_params(
                    &t.kind, &t.params,
                ),
                alignment: alignment_str(&t.alignment).to_string(),
                placement,
                reverse: t.reverse,
            }
        })
        .collect();
    // Deterministic (the reducer keeps clips in ≤1 transition, but never
    // depend on HashMap order for evaluation input).
    transitions.sort_by(|a, b| a.id.cmp(&b.id));

    let params: HashMap<String, serde_json::Value> = project
        .global_grading
        .params
        .as_object()
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default();

    let mut keyframe_tracks: HashMap<String, HashMap<String, KeyframeTrack>> = HashMap::new();
    for (clip_id, value) in &project.keyframes_by_clip {
        let Some(track_map) = value.as_object() else {
            continue;
        };
        let applied = project
            .clips
            .get(clip_id)
            .map(|c| c.applied_effects.as_slice())
            .unwrap_or(&[]);
        let canonical = canonical_keyframe_tracks(track_map, applied)
            .into_iter()
            .collect::<HashMap<_, _>>();
        if !canonical.is_empty() {
            keyframe_tracks.insert(clip_id.clone(), canonical);
        }
    }

    let mut fonts = project
        .fonts
        .iter()
        .map(|f| Font {
            name: f.name.clone(),
            post_script_name: f.post_script_name.clone(),
            url: f.url.clone(),
        })
        .collect::<Vec<_>>();
    let mut seen = fonts
        .iter()
        .map(|f| (f.name.clone(), f.post_script_name.clone()))
        .collect::<std::collections::HashSet<_>>();
    for row in octavius_core::fonts::all_font_rows() {
        let d = octavius_core::fonts::font_data_from_row(row);
        let key = (d.name.clone(), d.post_script_name.clone());
        if seen.insert(key.clone()) {
            fonts.push(Font {
                name: key.0,
                post_script_name: key.1,
                url: d.url,
            });
        }
    }
    for clip in project.clips.values() {
        if !matches!(clip.clip_type, ClipType::Text | ClipType::Caption) {
            continue;
        }
        let d = details_map(clip);
        let family = d.get("fontFamily").and_then(|v| v.as_str()).unwrap_or("");
        let url = d.get("fontUrl").and_then(|v| v.as_str()).unwrap_or("");
        let ps = d
            .get("postScriptName")
            .and_then(|v| v.as_str())
            .unwrap_or(family);
        if !family.is_empty() && !url.is_empty() {
            let key = (family.to_string(), ps.to_string());
            if seen.insert(key.clone()) {
                fonts.push(Font {
                    name: key.0,
                    post_script_name: key.1,
                    url: Some(url.to_string()),
                });
            }
        }
    }

    // Root-sequence background (TS authority — see the `background:` field
    // below for the full citation).
    let root_background = project
        .sequences
        .get(&project.root_sequence_id)
        .map(|s| s.background.clone());

    ProjectState {
        width,
        height,
        fps,
        duration_ms,
        // Background comes from the ROOT SEQUENCE, not the project.
        // TS `player.tsx:322`:
        //   const bgColor = useMemo(() => sequence?.background?.value || "#000000", ...)
        // and `bgColor` is what fills the program monitor
        // (`player.tsx:1407/1731/1807 backgroundColor: bgColor`).
        //
        // The project-level `background` field (`engine-core.ts:607`, default
        // "transparent") is read only by `useEngineBackground`, which has no
        // consumers anywhere in the frozen editor — so reading it here made a
        // cold-open project render an unset (transparent) background instead
        // of the sequence's black.
        //
        // The `||` is reproduced exactly: a missing root sequence or an EMPTY
        // value falls back to `#000000`. A literal "transparent" is a real
        // value TS keeps, so it is passed through rather than coerced to black.
        background: Background {
            bg_type: root_background
                .as_ref()
                .map(|b| b.bg_type.clone())
                .unwrap_or_else(|| "color".to_string()),
            value: root_background
                .map(|b| b.value.clone())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "#000000".to_string()),
        },
        tracks,
        clips,
        transitions,
        keyframe_tracks,
        fonts,
        global_grading: GlobalGrading {
            enabled: project.global_grading.enabled,
            params,
        },
        total_frames: ((duration_ms.max(0.0) / 1000.0) * fps).round().max(1.0) as u64,
    }
}

// ---------------------------------------------------------------------------
// Evaluation context (N5 → consumed by N6/N7)
// ---------------------------------------------------------------------------

/// A timeline clip resolved for one evaluation time: identity, ordering,
/// clip-local time and source time (`media-playhead.ts` scalar path).
#[derive(Debug, Clone)]
pub struct ActiveClipContext {
    pub clip_id: String,
    pub track_id: String,
    pub track_order: i32,
    /// `timeMs - display.from` (timeline-local).
    pub local_ms: f64,
    /// `trim.from + local * effectiveRate` (media-local, scalar rates only;
    /// keyframed speed ramps belong to N11).
    pub source_ms: f64,
    pub effective_rate: f64,
}

/// `media-playhead.ts` scalar path: `details.playbackRate` (default 1,
/// floored at 0.0625) times `details.timeRemap / 100` when present.
pub fn effective_playback_rate(clip: &octavius_core::model::Clip) -> f64 {
    let details = clip.details.as_object();
    let playback_rate = details
        .and_then(|m| m.get("playbackRate"))
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0);
    let mut rate = playback_rate;
    if let Some(pct) = details
        .and_then(|m| m.get("timeRemap"))
        .and_then(|v| v.as_f64())
    {
        rate *= pct / 100.0;
    }
    if rate == 0.0 || rate.is_nan() {
        rate = 1.0;
    }
    rate.max(MIN_EFFECTIVE_RATE)
}

/// Clip-local + source time at `time_ms` (caller guarantees containment).
pub fn clip_time_context(clip: &octavius_core::model::Clip, time_ms: f64) -> ActiveClipContext {
    let local_ms = (time_ms - clip.display.from).max(0.0);
    let rate = effective_playback_rate(clip);
    let order = 0;
    ActiveClipContext {
        clip_id: clip.id.clone(),
        track_id: clip.track_id.clone(),
        track_order: order,
        local_ms,
        source_ms: clip.trim.from + local_ms * rate,
        effective_rate: rate,
    }
}

/// `LiveEvaluationInput.getActiveClips` + source-time context:
/// `display.from <= t < display.to` (strict half-open — the 0.5ms boundary
/// epsilon lives in the filter/presentation path, owned by `ner-evaluation`),
/// sorted by `display.from`, with track order attached.
/// Transition-overlap extension is applied by `ner-evaluation` itself
/// (single overlap authority).
pub fn active_clips_at(project: &Project, time_ms: f64) -> Vec<ActiveClipContext> {
    let mut clips: Vec<&octavius_core::model::Clip> = project
        .clips
        .values()
        .filter(|c| c.display.from <= time_ms && time_ms < c.display.to)
        .collect();
    clips.sort_by(|a, b| {
        a.display
            .from
            .partial_cmp(&b.display.from)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    clips
        .into_iter()
        .map(|c| {
            let mut ctx = clip_time_context(c, time_ms);
            ctx.track_order = project
                .tracks
                .get(&c.track_id)
                .map(|t| t.order)
                .unwrap_or(0);
            ctx
        })
        .collect()
}

/// Evaluate the scene at `time_ms`: project → `ProjectState` →
/// `ner-evaluation` → `EvaluatedFrame`. N6 effects and N7 transitions are
/// applied inside `ner-evaluation` (effect stack → transition pass), so the
/// returned frame already carries the full chain state.
pub fn evaluate_scene(project: &Project, time_ms: f64) -> EvaluatedFrame {
    let state = project_to_state(project);
    let fps = scene_fps(project);
    let ctx = FrameContext {
        frame_index: frame_index_at(time_ms, fps),
        time_ms,
        fps,
        width: state.width,
        height: state.height,
        cancellation: CancellationToken::new(),
        measurer: None,
    };
    EvaluationEngine::new().evaluate(&state, &ctx)
}
