use ner_snapshot::{ProjectState, Transition, TransitionPlacement};
use tracing::info;

use super::types::*;

// ─── Handle Computation ───────────────────────────────────────────────────────

/// Compute the outgoing clip's available handle in milliseconds.
/// Handle = source media available beyond the visible edit point, accounting for playback rate.
fn compute_outgoing_handle(clip: &ner_snapshot::Clip, requested_duration_ms: f64) -> f64 {
    let playback_rate = clip
        .details
        .get("playbackRate")
        .and_then(|v| v.as_f64())
        .map(|r| r.max(0.0625))
        .unwrap_or(1.0);
    // All values in ms: trim.from/to are ms, display duration is ms
    let source_visible_end = clip.trim.from + (clip.display.to - clip.display.from) * playback_rate;
    let source_available = clip.trim.to - source_visible_end;
    let handle = (source_available / playback_rate).max(0.0);
    handle.min(requested_duration_ms)
}

/// Compute the incoming clip's available handle in milliseconds.
/// Handle = source media available before the visible edit point, accounting for playback rate.
fn compute_incoming_handle(clip: &ner_snapshot::Clip, requested_duration_ms: f64) -> f64 {
    let playback_rate = clip
        .details
        .get("playbackRate")
        .and_then(|v| v.as_f64())
        .map(|r| r.max(0.0625))
        .unwrap_or(1.0);
    // source_available is in ms (trim.from = source media position in ms)
    let source_available = clip.trim.from;
    let handle = (source_available / playback_rate).max(0.0);
    handle.min(requested_duration_ms)
}

// ─── Window Types ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct PresentationWindow {
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone)]
pub enum RenderWindowStatus {
    Renderable,
    Shortened,
    Unrenderable,
}

#[derive(Debug, Clone)]
pub struct RenderWindow {
    pub status: RenderWindowStatus,
    pub start: f64,
    pub end: f64,
    pub duration: f64,
}

#[derive(Debug, Clone)]
pub struct TransitionOverlap {
    pub presentation_window: PresentationWindow,
    pub render_window: RenderWindow,
    pub left_handle: f64,
    pub right_handle: f64,
    pub requested_duration_ms: f64,
    pub cut_point: f64,
}

// ─── Window Computation ───────────────────────────────────────────────────────

/// Minimum playable transition duration in ms. Below half a millisecond no
/// value can play as a transition (one 60 fps frame is 16.7 ms); such values
/// are float dust from drag/resize math. Mirrors MIN_TRANSITION_DURATION_MS
/// in the TS reducer (`transition-overlap.ts`), which refuses to store them.
pub const MIN_TRANSITION_DURATION_MS: f64 = 0.5;

fn compute_presentation_window(
    alignment: &str,
    duration_ms: f64,
    cut_point: f64,
) -> PresentationWindow {
    if duration_ms <= 0.0 {
        return PresentationWindow {
            start: cut_point,
            end: cut_point,
        };
    }
    match alignment {
        "start" => PresentationWindow {
            start: cut_point,
            end: cut_point + duration_ms,
        },
        "end" => PresentationWindow {
            start: cut_point - duration_ms,
            end: cut_point,
        },
        _ => {
            let half = duration_ms / 2.0;
            PresentationWindow {
                start: cut_point - half,
                end: cut_point + half,
            }
        }
    }
}

fn compute_render_window(
    alignment: &str,
    requested_duration_ms: f64,
    cut_point: f64,
    left_handle: f64,
    right_handle: f64,
    clip_display_duration_ms: f64,
) -> RenderWindow {
    // Mirrors Preview's getEffectiveTransitionSources() for BETWEEN placement
    // (video-editor/src/features/editor/engine/transition-overlap.ts:236).
    // A zero handle does NOT make the transition unrenderable when the clips
    // themselves have display time available — butt-joined clips that fully
    // consume their media must still produce a valid render window.
    let (effective_left, effective_right) = match alignment {
        // start: only the right handle matters (extends into incoming clip)
        "start" => (f64::INFINITY, right_handle),
        // end: only the left handle matters (extends into outgoing clip)
        "end" => (left_handle, f64::INFINITY),
        // center: fall back to the outgoing clip's display duration per side
        _ => (
            if left_handle > 0.0 {
                left_handle
            } else {
                clip_display_duration_ms
            },
            if right_handle > 0.0 {
                right_handle
            } else {
                clip_display_duration_ms
            },
        ),
    };

    let is_renderable = match alignment {
        "start" => effective_right > 0.0,
        "end" => effective_left > 0.0,
        _ => effective_left > 0.0 && effective_right > 0.0,
    };

    if !is_renderable {
        return RenderWindow {
            status: RenderWindowStatus::Unrenderable,
            start: cut_point,
            end: cut_point,
            duration: 0.0,
        };
    }

    let usable_duration = requested_duration_ms
        .min(effective_left)
        .min(effective_right);

    let status = if usable_duration < requested_duration_ms {
        RenderWindowStatus::Shortened
    } else {
        RenderWindowStatus::Renderable
    };

    match alignment {
        "start" => RenderWindow {
            status,
            start: cut_point,
            end: cut_point + usable_duration,
            duration: usable_duration,
        },
        "end" => RenderWindow {
            status,
            start: cut_point - usable_duration,
            end: cut_point,
            duration: usable_duration,
        },
        _ => {
            let half = usable_duration / 2.0;
            RenderWindow {
                status,
                start: cut_point - half,
                end: cut_point + half,
                duration: usable_duration,
            }
        }
    }
}

// ─── Main Overlap Computation ─────────────────────────────────────────────────

pub fn compute_transition_overlap(
    transition: &Transition,
    outgoing_clip: Option<&ner_snapshot::Clip>,
    incoming_clip: Option<&ner_snapshot::Clip>,
) -> TransitionOverlap {
    // Zero and float dust both mean "no transition": an empty presentation
    // window and an Unrenderable render window, so no frame can fall inside
    // and no blend is ever stamped. (See MIN_TRANSITION_DURATION_MS.)
    if transition.duration_ms < MIN_TRANSITION_DURATION_MS {
        return TransitionOverlap {
            presentation_window: PresentationWindow {
                start: 0.0,
                end: 0.0,
            },
            render_window: RenderWindow {
                status: RenderWindowStatus::Unrenderable,
                start: 0.0,
                end: 0.0,
                duration: 0.0,
            },
            left_handle: 0.0,
            right_handle: 0.0,
            requested_duration_ms: 0.0,
            cut_point: 0.0,
        };
    }

    // ── Edge placements (IN / OUT) ────────────────────────────────────────
    // Mirrors the editor's transitionIntervalMs(): the window sits entirely
    // inside the clip's own display range and the second side is BLACK.
    //   IN:  [display.from, display.from + duration)
    //   OUT: [display.to - duration, display.to)
    // No second clip exists, so handles are irrelevant — the clip's display
    // duration is the source window (getEffectiveTransitionSources IN/OUT).
    if matches!(
        transition.placement,
        TransitionPlacement::In | TransitionPlacement::Out
    ) {
        let clip = match outgoing_clip {
            Some(c) => c,
            None => {
                return TransitionOverlap {
                    presentation_window: PresentationWindow {
                        start: 0.0,
                        end: 0.0,
                    },
                    render_window: RenderWindow {
                        status: RenderWindowStatus::Unrenderable,
                        start: 0.0,
                        end: 0.0,
                        duration: 0.0,
                    },
                    left_handle: 0.0,
                    right_handle: 0.0,
                    requested_duration_ms: transition.duration_ms,
                    cut_point: 0.0,
                };
            }
        };
        let duration = transition.duration_ms;
        let (window_start, window_end, cut) = match transition.placement {
            TransitionPlacement::In => (
                clip.display.from,
                clip.display.from + duration,
                clip.display.from,
            ),
            _ => (clip.display.to - duration, clip.display.to, clip.display.to),
        };
        return TransitionOverlap {
            presentation_window: PresentationWindow {
                start: window_start,
                end: window_end,
            },
            render_window: RenderWindow {
                status: RenderWindowStatus::Renderable,
                start: window_start,
                end: window_end,
                duration,
            },
            left_handle: duration,
            right_handle: duration,
            requested_duration_ms: duration,
            cut_point: cut,
        };
    }

    // The cut point is where the outgoing clip ends (display.to)
    let cut_point = outgoing_clip.map(|c| c.display.to).unwrap_or(0.0);

    let left_handle = outgoing_clip
        .map(|c| compute_outgoing_handle(c, transition.duration_ms))
        .unwrap_or(0.0);
    let right_handle = incoming_clip
        .map(|c| compute_incoming_handle(c, transition.duration_ms))
        .unwrap_or(0.0);

    let presentation_window =
        compute_presentation_window(&transition.alignment, transition.duration_ms, cut_point);
    // Preview passes the OUTGOING clip's display duration as the fallback for
    // both sides (computeTransitionOverlap → clipDisplayDurationMs).
    let clip_display_duration_ms = outgoing_clip
        .map(|c| (c.display.to - c.display.from).max(0.0))
        .unwrap_or(0.0);
    let render_window = compute_render_window(
        &transition.alignment,
        transition.duration_ms,
        cut_point,
        left_handle,
        right_handle,
        clip_display_duration_ms,
    );

    TransitionOverlap {
        presentation_window,
        render_window,
        left_handle,
        right_handle,
        requested_duration_ms: transition.duration_ms,
        cut_point,
    }
}

/// Check whether `time_ms` falls inside the presentation window for a given clip.
pub fn is_in_transition_window(
    transition: &Transition,
    outgoing_clip: Option<&ner_snapshot::Clip>,
    incoming_clip: Option<&ner_snapshot::Clip>,
    clip_id: &str,
    time_ms: f64,
) -> bool {
    let overlap = compute_transition_overlap(transition, outgoing_clip, incoming_clip);
    let pw = &overlap.presentation_window;
    let matches_clip = transition.incoming_clip_id.as_deref() == Some(clip_id)
        || transition.outgoing_clip_id == clip_id;
    matches_clip && time_ms >= pw.start && time_ms <= pw.end
}

/// Build adjusted incoming clip with compensated trim for the transition window.
/// This is the equivalent of Preview's buildAdjustedIncoming().
/// Freeze guard: when the clip lacks enough pre-roll handle (trim.from) to
/// play the pulled-back segment, return the clip UNADJUSTED. The old
/// `.max(0.0)` clamp fabricated frames before the in-point, so by the end of
/// the transition window the clip had advanced past what the post-transition
/// normal mapping expects — a visible rewind at the boundary (preview and
/// export alike). Unadjusted, evaluate_clip clamps negative local time so B
/// holds its first frame until its real display.from: continuous handoff.
pub fn adjusted_incoming(
    clip: &ner_snapshot::Clip,
    overlap: &TransitionOverlap,
) -> (f64 /* display_from */, f64 /* trim_from */) {
    let pw_start = overlap.presentation_window.start;
    if clip.display.from <= pw_start {
        return (clip.display.from, clip.trim.from);
    }
    let delta_ms = clip.display.from - pw_start;
    let playback_rate = clip
        .details
        .get("playbackRate")
        .and_then(|v| v.as_f64())
        .map(|r| r.max(0.0625))
        .unwrap_or(1.0);
    // Source media consumed while playing the pulled-back segment.
    let needed_source_ms = delta_ms * playback_rate;
    if clip.trim.from < needed_source_ms {
        return (clip.display.from, clip.trim.from);
    }
    let compensated_trim = clip.trim.from - needed_source_ms;
    (pw_start, compensated_trim)
}

/// Build adjusted outgoing clip with extended display.to for the presentation window.
/// This is the equivalent of Preview's buildAdjustedOutgoing().
pub fn adjusted_outgoing(clip: &ner_snapshot::Clip, overlap: &TransitionOverlap) -> f64 /* display_to */
{
    clip.display.to.max(overlap.presentation_window.end)
}

pub fn compute_transition_progress(
    transition: &Transition,
    overlap: &TransitionOverlap,
    ctx: &FrameContext,
) -> f64 {
    let rw = &overlap.render_window;
    match rw.status {
        RenderWindowStatus::Unrenderable => return 0.0,
        _ => {}
    }
    let raw = ((ctx.time_ms - rw.start) / rw.duration).clamp(0.0, 1.0);
    apply_easing(raw, &transition.easing)
}

/// When `transition.reverse` is set, invert the spatial sweep/motion direction
/// while preserving endpoint continuity (p remains monotonic 0 -> 1: Clip A at
/// transition start, Clip B at transition end).
pub fn apply_spatial_reverse(kind: &str, params: &mut std::collections::HashMap<String, f64>) {
    params.insert("reverse".to_string(), 1.0);

    // Invert angle-based sweeps by 180 degrees
    let is_angle_wipe = matches!(
        kind,
        "ocx-linear-wipe"
            | "ocx-soft-wipe"
            | "ocx-neon-wipe"
            | "clock-wipe"
            | "ocx-radial-wipe"
            | "ocx-pinwheel"
            | "ocx-wedge-wipe"
            | "ocx-star-wipe-impact"
            | "ocx-tr-directional-blur-transition"
    );
    if is_angle_wipe
        || params.contains_key("angle")
        || params.contains_key("startAngle")
        || params.contains_key("start_angle")
    {
        let current_angle = params.get("angle").copied().unwrap_or(0.0);
        params.insert("angle".to_string(), (current_angle + 180.0) % 360.0);
        if let Some(sa) = params.get_mut("startAngle") {
            *sa = (*sa + 180.0) % 360.0;
        }
        if let Some(sa) = params.get_mut("start_angle") {
            *sa = (*sa + 180.0) % 360.0;
        }
    }

    // Invert direction-based sweeps
    let is_core_dir = matches!(kind, "wipe" | "slide" | "ocx-whip" | "ocx-push" | "ocx-band-slide");
    let is_vendor_dir = matches!(
        kind,
        "ocx-tr-panel-wipe"
            | "ocx-tr-stretch-wipe"
            | "ocx-tr-shape-flow"
            | "ocx-push"
            | "slide"
            | "ocx-whip"
            | "ocx-roll"
            | "ocx-tr-roll-3d"
            | "ocx-tr-film-roll"
            | "ocx-stretch"
            | "ocx-tr-block-motion"
            | "ocx-tr-flip-motion"
            | "ocx-tr-spin-3d"
            | "ocx-tr-spinback-3d"
            | "ocx-tr-fold-motion"
            | "ocx-tr-pull-motion"
            | "ocx-tr-spring-motion"
            | "ocx-tr-travel-motion"
            | "ocx-tr-mirror-transition"
            | "ocx-wave"
            | "ocx-tr-whip-legacy"
            | "ocx-tr-push-legacy"
            | "ocx-tr-slide-legacy"
            | "ocx-block-motion"
            | "ocx-pop-motion"
            | "ocx-pull-motion"
            | "ocx-spring-motion"
            | "ocx-stretch-impact"
            | "ocx-motion-camera"
            | "ocx-motion-tween"
            | "ocx-film-roll"
            | "ocx-mirror-impact"
            | "ocx-panel-wipe"
            | "ocx-plateau-wipe"
            | "ocx-stretch-wipe"
            | "ocx-wave-impact"
    );

    if is_vendor_dir {
        // Vendor convention: 0=North, 1=East, 2=South, 3=West
        // Inverting sweep: 0 <-> 2, 1 <-> 3
        let current_dir = params.get("direction").copied().unwrap_or(3.0) as i32;
        let rev_dir = match current_dir {
            0 => 2,
            1 => 3,
            2 => 0,
            _ => 1,
        };
        params.insert("direction".to_string(), rev_dir as f64);
    } else if is_core_dir || params.contains_key("direction") {
        // Core Octavius wipe/slide convention: 0=Left, 1=Right, 2=Top, 3=Bottom
        // Inverting sweep: 0 <-> 1, 2 <-> 3
        let default_dir = if matches!(kind, "slide" | "ocx-whip") {
            1.0
        } else {
            0.0
        };
        let current_dir = params.get("direction").copied().unwrap_or(default_dir) as i32;
        let rev_dir = match current_dir {
            0 => 1,
            1 => 0,
            2 => 3,
            _ => 2,
        };
        params.insert("direction".to_string(), rev_dir as f64);
    }
}

pub fn evaluate_transitions(
    project: &ProjectState,
    ctx: &FrameContext,
    clips: &mut Vec<EvaluatedClip>,
    frame_idx: u64,
    is_representative: bool,
) {
    for transition in &project.transitions {
        // Zero AND float dust are both unplayable. Zero never reaches the log
        // line below (this skip); dust (0 < d < 0.5 ms) WOULD take the nonzero
        // path and format as duration_ms=0.00 on a zero-width Shortened window
        // — the confusing terminal line this guards. Name the offender (at
        // representative frames only) so the terminal explains the missing
        // blend: which transition, its exact stored duration, and the fix
        // (delete and re-create with a real duration — never invent one).
        // Mirrors MIN_TRANSITION_DURATION_MS in the TS reducer, which refuses
        // to store such values going forward.
        if transition.duration_ms < MIN_TRANSITION_DURATION_MS {
            if is_representative {
                tracing::warn!(
                    target: "native_preview",
                    "[NATIVE-PREVIEW][TRANSITION] transition={} kind={} SKIPPED duration_ms={:.4} (unplayable: zero or sub-millisecond dust) outgoing={} incoming={:?}",
                    transition.id,
                    transition.kind,
                    transition.duration_ms,
                    transition.outgoing_clip_id,
                    transition.incoming_clip_id,
                );
            }
            continue;
        }

        let outgoing_clip = project
            .clips
            .iter()
            .find(|c| c.id == transition.outgoing_clip_id);
        let incoming_clip = transition
            .incoming_clip_id
            .as_ref()
            .and_then(|id| project.clips.iter().find(|c| c.id == *id));

        // PREVIEW_FIX Phase 6 — malformed saved projects may reference audio
        // (or other non-visual) clips in a video transition. Never route
        // those into visual composition; skip the transition instead.
        let outgoing_visual = outgoing_clip.is_some_and(|c| {
            matches!(
                c.clip_type,
                ner_snapshot::ClipType::Video | ner_snapshot::ClipType::Image
            )
        });
        if !outgoing_visual {
            tracing::info!(
                target: "native_preview",
                "[NATIVE-PREVIEW][TRANSITION] transition={} kind={} SKIPPED (non-visual outgoing clip {:?})",
                transition.id,
                transition.kind,
                transition.outgoing_clip_id,
            );
            continue;
        }
        if transition.incoming_clip_id.is_some()
            && incoming_clip.is_none_or(|c| {
                !matches!(
                    c.clip_type,
                    ner_snapshot::ClipType::Video | ner_snapshot::ClipType::Image
                )
            })
        {
            tracing::info!(
                target: "native_preview",
                "[NATIVE-PREVIEW][TRANSITION] transition={} kind={} SKIPPED (non-visual incoming clip {:?})",
                transition.id,
                transition.kind,
                transition.incoming_clip_id,
            );
            continue;
        }

        let overlap = compute_transition_overlap(transition, outgoing_clip, incoming_clip);
        let progress = compute_transition_progress(transition, &overlap, ctx);

        let pw = &overlap.presentation_window;
        let rw = &overlap.render_window;

        // Blend-active frames log even when they are not sampled representatives:
        // the sampler (frame 0 or % 68) otherwise prints progress=0.000 far
        // outside the window and never the midpoint weights. A 500 ms window
        // at 30 fps is ~15 frames × 3 lines per pass — bounded, and exactly
        // the start/mid/end evidence a transition diagnosis needs.
        let in_blend = progress > 0.0 && progress < 1.0;
        let log_this = is_representative || in_blend;

        if log_this {
            // A zero handle does NOT shrink the window: compute_render_window
            // falls back to the outgoing clip's display duration per side, so
            // `left_handle=0.00 right_handle=0.00` with `rw_status=Renderable`
            // is the EXPECTED butt-joined shape, not a failure. Log the
            // effective values alongside the raw ones so a pasted line cannot
            // misread "zero handles" as "unrenderable".
            let clip_display_ms = outgoing_clip
                .map(|c| (c.display.to - c.display.from).max(0.0))
                .unwrap_or(0.0);
            let eff_left = if overlap.left_handle > 0.0 {
                overlap.left_handle
            } else {
                clip_display_ms
            };
            let eff_right = if overlap.right_handle > 0.0 {
                overlap.right_handle
            } else {
                clip_display_ms
            };
            // Resolved source times for BOTH sides of the transition pair.
            // Observational only: read straight off the already-evaluated
            // clips (clip_eval computed `media.local_time_ms` against the
            // transition-adjusted trim). A same-source pair shares one
            // decoder, so these two numbers name the two concurrent source
            // positions the single shared child must satisfy.
            let out_local = clips
                .iter()
                .find(|c| c.clip_id == transition.outgoing_clip_id)
                .and_then(|c| c.media.as_ref().map(|m| m.local_time_ms));
            let in_local = transition
                .incoming_clip_id
                .as_ref()
                .and_then(|id| clips.iter().find(|c| &c.clip_id == id))
                .and_then(|c| c.media.as_ref().map(|m| m.local_time_ms));
            info!(
                "[TRANSITION] frame={} transition={} outgoing={} incoming={:?} kind={} alignment={} duration_ms={:.2} progress={:.3} \
                 timeline_ms={:.2} out_local={:?} in_local={:?} \
                 pw=({:.2}..{:.2}) rw=({:.2}..{:.2} rw_dur={:.2} rw_status={:?}) \
                 left_handle={:.2} right_handle={:.2} eff_handles=({:.2},{:.2})",
                frame_idx, transition.id, transition.outgoing_clip_id,
                transition.incoming_clip_id, transition.kind, transition.alignment,
                transition.duration_ms, progress,
                ctx.time_ms, out_local, in_local,
                pw.start, pw.end, rw.start, rw.end, rw.duration, rw.status,
                overlap.left_handle, overlap.right_handle, eff_left, eff_right,
            );
        }

        for clip in clips.iter_mut() {
            // ── Edge placements (IN / OUT): single clip against BLACK ─────
            // Mirrors the preview's WebGL compositor: the clip occupies side A
            // (OUT) or side B (IN); the other side is an opaque black source.
            // All kinds — including dissolves — go through the Transition-node
            // path so the blend target is black, never the project background.
            if !matches!(transition.placement, TransitionPlacement::Between) {
                let clip_is_subject = clip.clip_id == transition.outgoing_clip_id
                    || transition.incoming_clip_id.as_deref() == Some(clip.clip_id.as_str());
                // Window-inclusive check (not just 0 < p < 1) so the first
                // frame at exactly pw.start renders black for IN and the
                // last frame at pw.end renders correctly — strict p would
                // skip the boundary frame and show the raw clip.
                let in_window = ctx.time_ms + 0.5 >= pw.start && ctx.time_ms - 0.5 <= pw.end;
                let resolved_kind = crate::types::resolve_donor_transition_alias(&transition.kind);
                if clip_is_subject && in_window {
                    clip.transition_kind = Some(resolved_kind.to_string());
                    clip.transition_params = if transition.resolved_controls.is_empty() {
                        transition.params.clone()
                    } else {
                        transition.resolved_controls.clone()
                    };
                    if transition.reverse {
                        apply_spatial_reverse(resolved_kind, &mut clip.transition_params);
                    }
                    clip.transition_progress = progress;
                    // No real pair clip — the builder substitutes opaque black.
                    // IN: the clip is the INCOMING side (black → clip).
                    // OUT: the clip is the OUTGOING side (clip → black).
                    clip.transition_pair_clip_id = None;
                    clip.transition_is_incoming = transition.placement == TransitionPlacement::In;
                }
                continue;
            }

            // BETWEEN cross-dissolves and other paired transitions produce a
            // single A/B output. Two source-over layers attenuate A twice.
            // Additive dissolve retains its separate additive-layer contract.
            let resolved_kind = crate::types::resolve_donor_transition_alias(&transition.kind);
            if resolved_kind != "ocx-additive-dissolve" {
                let in_window = ctx.time_ms + 0.5 >= pw.start && ctx.time_ms - 0.5 <= pw.end;
                if in_window {
                    let is_subject = clip.clip_id == transition.outgoing_clip_id
                        || Some(&clip.clip_id) == transition.incoming_clip_id.as_ref();
                    if is_subject {
                        clip.transition_kind = Some(resolved_kind.to_string());
                        // Prefer JS-resolved controls (defaultUniforms + params merged)
                        // so the native runtime matches the editor preview exactly.
                        // Fall back to raw params only if resolution was unavailable.
                        clip.transition_params = if transition.resolved_controls.is_empty() {
                            transition.params.clone()
                        } else {
                            transition.resolved_controls.clone()
                        };
                        if transition.reverse {
                            apply_spatial_reverse(resolved_kind, &mut clip.transition_params);
                        }
                        clip.transition_progress = progress;
                        // Store the paired clip ID so the render graph builder can wire them together
                        if clip.clip_id == transition.outgoing_clip_id {
                            clip.transition_pair_clip_id = transition.incoming_clip_id.clone();
                            clip.transition_is_incoming = false;
                        }
                        if Some(&clip.clip_id) == transition.incoming_clip_id.as_ref() {
                            clip.transition_pair_clip_id =
                                Some(transition.outgoing_clip_id.clone());
                            clip.transition_is_incoming = true;
                        }
                    }
                }
            }

            if resolved_kind == "ocx-additive-dissolve" {
                if clip.clip_id == transition.outgoing_clip_id {
                    let old_opacity = clip.transition_opacity;
                    // Additive dissolve keeps the outgoing layer at full opacity.
                    clip.transition_opacity = 1.0;
                    if log_this {
                        info!(
                            "[TRANSITION] frame={} outgoing_clip={} opacity: {:.3} -> {:.3} kind={}",
                            frame_idx,
                            clip.clip_id,
                            old_opacity,
                            clip.transition_opacity,
                            transition.kind
                        );
                    }
                }
                if Some(&clip.clip_id) == transition.incoming_clip_id.as_ref() {
                    let old_opacity = clip.transition_opacity;
                    clip.transition_opacity = progress;
                    clip.additive_blend = resolved_kind == "ocx-additive-dissolve";
                    if log_this {
                        info!(
                            "[TRANSITION] frame={} incoming_clip={} opacity: {:.3} -> {:.3} kind={} additive_blend={}",
                            frame_idx, clip.clip_id, old_opacity, clip.transition_opacity,
                            transition.kind, clip.additive_blend
                        );
                    }
                }
            }
        }
    }
}

/// Check if a clip's visibility should be extended into the presentation window.
pub fn get_adjusted_display_to(clip: &ner_snapshot::Clip, project: &ProjectState) -> f64 {
    let mut max_to = clip.display.to;
    for transition in &project.transitions {
        if transition.outgoing_clip_id == clip.id && transition.duration_ms > 0.0 {
            let outgoing = project
                .clips
                .iter()
                .find(|c| c.id == transition.outgoing_clip_id);
            let incoming = transition
                .incoming_clip_id
                .as_ref()
                .and_then(|id| project.clips.iter().find(|c| c.id == *id));
            let overlap = compute_transition_overlap(transition, outgoing, incoming);
            let adj = adjusted_outgoing(clip, &overlap);
            if adj > max_to {
                max_to = adj;
            }
        }
    }
    max_to
}

/// Get the adjusted trim.from for an incoming clip during a transition.
pub fn get_adjusted_trim_from(clip: &ner_snapshot::Clip, project: &ProjectState) -> f64 {
    for transition in &project.transitions {
        if transition.incoming_clip_id.as_deref() == Some(&clip.id) && transition.duration_ms > 0.0
        {
            let outgoing = project
                .clips
                .iter()
                .find(|c| c.id == transition.outgoing_clip_id);
            let incoming = Some(clip);
            let overlap = compute_transition_overlap(transition, outgoing, incoming);
            let (_, trim_from) = adjusted_incoming(clip, &overlap);
            return trim_from;
        }
    }
    clip.trim.from
}

/// Transition progress easing — an exact port of the frozen TypeScript
/// polynomial set.
///
/// TS authority: `engine/transition-overlap.ts:67-82` (`applyEasing`), which is
/// byte-identical to `engine/transition-context.ts:81-96` and
/// `render/render-graph.ts:243-247`:
/// ```ts
/// case "ease-in":          return raw * raw;
/// case "ease-out":         return 1 - (1 - raw) * (1 - raw);
/// case "ease-in-out":      return 3*raw*raw - 2*raw*raw*raw;      // smoothstep
/// case "ease-in-out-cubic":return raw < 0.5
///                                 ? 4*raw*raw*raw
///                                 : 1 - Math.pow(-2*raw + 2, 3) / 2;
/// default:                 return raw;
/// ```
///
/// The previous implementation used CSS `cubic-bezier()` approximations
/// (`cubic-bezier(0.42,0,1,1)` etc.), which are NOT the same curves — e.g. at
/// `t = 0.5` the TS `ease-in` gives exactly `0.25` while the bezier gives
/// ≈`0.3154`. Every eased transition therefore rendered at the wrong progress.
///
/// `spring` is taken from `render/transition-engine.ts:38-39`, the only TS file
/// that defines it (and the value the transition easing picker offers):
/// ```ts
/// case "spring": return 1 - Math.cos(p * Math.PI * 2.5) * Math.exp(-p * 4);
/// ```
///
/// `t` is expected to be pre-clamped to `[0,1]` by the caller
/// (`compute_transition_progress`), matching TS `evaluateProgress`.
/// The canonical softness band scale.
///
/// The panel controls softness in PERCENT (0..100). Every render backend
/// consumes a BAND: the smoothstep half-width around the progress edge, in
/// normalised progress space.
///
/// ```text
/// s_band = clamp(s_ui, 0, 100) / 100 × 0.15
/// ```
///
/// The conversion happens ONCE, at the snapshot boundary (the transition
/// param encoder). A backend that receives a softness value consumes it as
/// a band and must NOT divide by 100 again — that double conversion is what
/// made the native wipe 666× too wide.
pub const SOFTNESS_BAND_SCALE: f64 = 0.15;

/// The canonical softness band for a UI softness value (percent).
#[inline]
pub fn softness_band(softness_ui: f64) -> f64 {
    if !softness_ui.is_finite() {
        return 0.0;
    }
    (softness_ui.clamp(0.0, 100.0) / 100.0) * SOFTNESS_BAND_SCALE
}

pub fn apply_easing(t: f64, easing: &str) -> f64 {
    match easing {
        "linear" => t,
        "ease-in" => t * t,
        "ease-out" => 1.0 - (1.0 - t) * (1.0 - t),
        "ease-in-out" => 3.0 * t * t - 2.0 * t * t * t,
        "ease-in-out-cubic" => {
            if t < 0.5 {
                4.0 * t * t * t
            } else {
                1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
            }
        }
        "spring" => 1.0 - (t * std::f64::consts::PI * 2.5).cos() * (-t * 4.0).exp(),
        // Unknown/absent easing falls through unchanged (TS `default: return raw`).
        _ => t,
    }
}

// NOTE: the `cubic_bezier` helper that used to live here was removed together
// with the bezier-based transition easing. Keyframe *segment* easing still uses
// cubic-bezier (see `ner_curves::segment_progress`), because TS keyframe
// interpolation genuinely is a cubic-bezier there — only transition
// progress uses the polynomial set above.

// ─── Deprecated, kept for API compatibility ───────────────────────────────────
// These are replaced by compute_transition_overlap(). Keep the existing
// transition_window() for callers that haven't migrated yet.

/// Legacy window computation (no handle awareness).
/// Prefer compute_transition_overlap().
pub fn transition_window(
    transition: &Transition,
    outgoing_clip: Option<&ner_snapshot::Clip>,
    incoming_clip: Option<&ner_snapshot::Clip>,
) -> (f64, f64) {
    let overlap = compute_transition_overlap(transition, outgoing_clip, incoming_clip);
    (
        overlap.presentation_window.start,
        overlap.presentation_window.end,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ner_protocol::snapshot::{TimeRange, Transform as SnapshotTransform};
    use ner_snapshot::ClipType;

    /// Smallest valid snapshot clip for the overlap math.
    fn snapshot_clip(id: &str, display: (f64, f64), trim: (f64, f64)) -> ner_snapshot::Clip {
        ner_snapshot::Clip {
            id: id.to_string(),
            name: id.to_string(),
            clip_type: ClipType::Video,
            track_id: "v1".to_string(),
            display: TimeRange { from: display.0, to: display.1 },
            trim: TimeRange { from: trim.0, to: trim.1 },
            transform: SnapshotTransform::default(),
            details: std::collections::HashMap::new(),
            effects: Vec::new(),
            keyframe_ids: Vec::new(),
            source_fps: Some(24.0),
            source_duration: Some(10.0),
            is_merged: false,
            merged_clip_data: Vec::new(),
            colormatte_color: None,
        }
    }

    /// R-01: the render window and progress are MEASURED through the real
    /// production functions, never assumed. This pins the boundary contract:
    /// p(render.start) = 0, p(render.end) = 1, p monotonic inside.
    #[test]
    fn r01_render_window_and_progress_are_measured_not_assumed() {
        let a = snapshot_clip("a", (0.0, 1000.0), (0.0, 2000.0));
        let b = snapshot_clip("b", (1000.0, 2000.0), (1500.0, 2000.0));
        let transition = Transition {
            id: "t1".to_string(),
            kind: "cross-dissolve".to_string(),
            outgoing_clip_id: "a".to_string(),
            incoming_clip_id: Some("b".to_string()),
            duration_ms: 500.0,
            easing: "linear".to_string(),
            params: std::collections::HashMap::new(),
            resolved_controls: std::collections::HashMap::new(),
            alignment: "center".to_string(),
            placement: TransitionPlacement::Between,
            reverse: false,
        };
        let overlap = compute_transition_overlap(&transition, Some(&a), Some(&b));
        let rw = &overlap.render_window;
        let progress = |t: f64| {
            compute_transition_progress(
                &transition,
                &overlap,
                &FrameContext {
                    frame_index: 0,
                    time_ms: t,
                    fps: 24.0,
                    width: 16,
                    height: 16,
                    cancellation: crate::types::frame::CancellationToken::new(),
                    measurer: None,
                },
            )
        };
        eprintln!(
            "R-01 render window: start={} end={} duration={} cut={} presentation=[{}, {}]",
            rw.start,
            rw.end,
            rw.duration,
            overlap.cut_point,
            overlap.presentation_window.start,
            overlap.presentation_window.end
        );
        for t in [1000.0, 1125.0, 1187.0] {
            eprintln!("R-01 p({t}) = {}", progress(t));
        }
        assert!((progress(rw.start) - 0.0).abs() < 1e-12, "p at render start must be 0");
        assert!((progress(rw.end) - 1.0).abs() < 1e-12, "p at render end must be 1");
        assert!(progress(1000.0) <= progress(1125.0) && progress(1125.0) <= progress(1187.0));
    }

    /// The canonical transition easing contract.
    ///
    /// These vectors are the cross-language golden set: the TypeScript
    /// mirror (`apps/editor-ui/src/features/editor/transitions/easing.ts`)
    /// is pinned to the SAME numbers in
    /// `apps/editor-ui/tests/transition-easing-parity.test.ts`. If either
    /// side changes a formula, one of the two suites fails.
    ///
    /// Note `ease-in-out` is the SMOOTHSTEP (3t² − 2t³): at t = 0.25 it is
    /// 0.15625, where the quadratic ease-in-out (2t²) would be 0.125. The
    /// browser preview used to implement the quadratic form, so the preview
    /// and the native renderer drew different blend curves.
    #[test]
    fn transition_easing_matches_the_canonical_vectors() {
        const T: [f64; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

        for t in T {
            let expect = |want: f64| {
                assert!(
                    (apply_easing(t, "linear") - want).abs() < 1e-12,
                    "linear({t}) = {} != {want}",
                    apply_easing(t, "linear")
                );
            };
            expect(t);
        }

        // ease-in: t²
        for t in T {
            let got = apply_easing(t, "ease-in");
            assert!((got - t * t).abs() < 1e-12, "ease-in({t}) = {got}");
        }
        // ease-out: 1 − (1 − t)²
        for t in T {
            let got = apply_easing(t, "ease-out");
            let want = 1.0 - (1.0 - t) * (1.0 - t);
            assert!(
                (got - want).abs() < 1e-12,
                "ease-out({t}) = {got} != {want}"
            );
        }
        // ease-in-out: 3t² − 2t³ (smoothstep)
        for t in T {
            let got = apply_easing(t, "ease-in-out");
            let want = 3.0 * t * t - 2.0 * t * t * t;
            assert!(
                (got - want).abs() < 1e-12,
                "ease-in-out({t}) = {got} != {want}"
            );
        }
        assert!(
            (apply_easing(0.25, "ease-in-out") - 0.15625).abs() < 1e-12,
            "smoothstep ease-in-out at 0.25 is 0.15625, not the quadratic 0.125"
        );
        // ease-in-out-cubic: 4t³ below the midpoint, 1 − (−2t + 2)³/2 above
        for t in T {
            let got = apply_easing(t, "ease-in-out-cubic");
            let want = if t < 0.5 {
                4.0 * t * t * t
            } else {
                1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
            };
            assert!(
                (got - want).abs() < 1e-12,
                "ease-in-out-cubic({t}) = {got} != {want}"
            );
        }
        // spring: 1 − cos(2.5πt)·e^(−4t)
        for t in T {
            let got = apply_easing(t, "spring");
            let want = 1.0 - (t * std::f64::consts::PI * 2.5).cos() * (-t * 4.0).exp();
            assert!((got - want).abs() < 1e-12, "spring({t}) = {got} != {want}");
        }
    }

    #[test]
    fn an_unknown_easing_falls_through_unchanged() {
        // An unknown easing is never silently turned into a DIFFERENT curve.
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            assert!((apply_easing(t, "not-an-easing") - t).abs() < 1e-12);
            assert!((apply_easing(t, "") - t).abs() < 1e-12);
        }
    }

    fn make_clip(id: &str, display: (f64, f64), trim: (f64, f64)) -> ner_snapshot::Clip {
        ner_snapshot::Clip {
            id: id.to_string(),
            name: id.to_string(),
            clip_type: ClipType::Video,
            track_id: "track-1".to_string(),
            display: TimeRange {
                from: display.0,
                to: display.1,
            },
            trim: TimeRange {
                from: trim.0,
                to: trim.1,
            },
            transform: SnapshotTransform {
                x: 0.0,
                y: 0.0,
                scale_x: 1.0,
                scale_y: 1.0,
                rotate: 0.0,
                opacity: 1.0,
                flip_x: false,
                flip_y: false,
                anchor_x: 0.5,
                anchor_y: 0.5,
            },
            details: std::collections::HashMap::new(),
            effects: vec![],
            keyframe_ids: vec![],
            source_fps: None,
            source_duration: None,
            is_merged: false,
            merged_clip_data: vec![],
            colormatte_color: None,
        }
    }

    fn make_transition(duration_ms: f64) -> Transition {
        Transition {
            id: "t-1".to_string(),
            kind: "ocx-push".to_string(),
            outgoing_clip_id: "clip-a".to_string(),
            incoming_clip_id: Some("clip-b".to_string()),
            duration_ms,
            easing: "linear".to_string(),
            params: std::collections::HashMap::new(),
            resolved_controls: std::collections::HashMap::new(),
            alignment: "center".to_string(),
            placement: TransitionPlacement::Between,
            reverse: false,
        }
    }

    /// Butt-joined clips that fully consume their media have zero handles on
    /// both sides. Preview falls back to the clip's display duration and
    /// renders the full requested window — native must match, not report
    /// Unrenderable (this was the real-export failure: rw_dur=0 meant no
    /// RenderNode::Transition was ever emitted).
    #[test]
    fn butt_joined_clips_produce_renderable_window() {
        let a = make_clip("clip-a", (0.0, 9109.0), (0.0, 9109.0));
        let b = make_clip("clip-b", (9109.0, 18218.0), (0.0, 9109.0));
        let t = make_transition(500.0);

        let overlap = compute_transition_overlap(&t, Some(&a), Some(&b));

        assert_eq!(overlap.left_handle, 0.0);
        assert_eq!(overlap.right_handle, 0.0);
        assert_eq!(
            std::format!("{:?}", overlap.render_window.status),
            "Renderable"
        );
        assert!((overlap.render_window.duration - 500.0).abs() < 1e-9);
        assert!((overlap.render_window.start - 8859.0).abs() < 1e-9);
        assert!((overlap.render_window.end - 9359.0).abs() < 1e-9);
    }

    /// Zero and float dust are both unplayable: no presentation window, no
    /// render window, no handles. Dust (0 < d < 0.5 ms) previously took the
    /// nonzero path and formatted as duration_ms=0.00 on a zero-width
    /// Shortened window — the confusing terminal line. Exactly 0.5 ms (the
    /// threshold) still renders normally.
    #[test]
    fn zero_and_dust_durations_are_unrenderable() {
        let a = make_clip("clip-a", (0.0, 9109.0), (0.0, 9109.0));
        let b = make_clip("clip-b", (9109.0, 18218.0), (0.0, 9109.0));
        for dust in [0.0, 0.004, 0.499] {
            let t = make_transition(dust);
            let overlap = compute_transition_overlap(&t, Some(&a), Some(&b));
            assert_eq!(
                std::format!("{:?}", overlap.render_window.status),
                "Unrenderable",
                "duration {dust} must not produce a window"
            );
            assert_eq!(overlap.render_window.duration, 0.0);
            assert_eq!(overlap.left_handle, 0.0);
            assert_eq!(overlap.right_handle, 0.0);
        }
        let t = make_transition(0.5);
        let overlap = compute_transition_overlap(&t, Some(&a), Some(&b));
        assert_eq!(
            std::format!("{:?}", overlap.render_window.status),
            "Renderable"
        );
        assert!((overlap.render_window.duration - 0.5).abs() < 1e-9);
    }

    /// Progress must be non-zero inside the render window for butt-joined
    /// clips (previously always 0 because the window was Unrenderable).
    #[test]
    fn progress_advances_for_butt_joined_clips() {
        let a = make_clip("clip-a", (0.0, 9109.0), (0.0, 9109.0));
        let b = make_clip("clip-b", (9109.0, 18218.0), (0.0, 9109.0));
        let t = make_transition(500.0);
        let overlap = compute_transition_overlap(&t, Some(&a), Some(&b));

        let ctx = FrameContext {
            time_ms: 9109.0,
            frame_index: 273,
            fps: 30.0,
            width: 1920,
            height: 1080,
            cancellation: CancellationToken::new(),
            measurer: None,
        };
        let progress = compute_transition_progress(&t, &overlap, &ctx);
        assert!(
            (progress - 0.5).abs() < 1e-9,
            "progress at cut point should be 0.5, got {}",
            progress
        );
    }

    /// Incoming trim compensation must subtract the full delta in MILLISECONDS.
    /// Regression: the delta was divided by 1000 (treated as seconds), so the
    /// incoming clip's source time ran ~delta_ms ahead of Preview near the cut,
    /// pushing decoder seeks into invalid territory (frame_too_small / blank
    /// frames around the boundary).
    #[test]
    fn adjusted_incoming_compensates_trim_in_ms() {
        // Clip B starts at timeline 9109 with 1000ms of pre-roll media.
        let b = make_clip("clip-b", (9109.0, 18218.0), (1000.0, 10109.0));
        let a = make_clip("clip-a", (0.0, 9109.0), (0.0, 9109.0));
        let t = make_transition(500.0);
        let overlap = compute_transition_overlap(&t, Some(&a), Some(&b));

        // presentation window: 8859..9359 → delta = 9109 - 8859 = 250ms
        let (adj_display_from, adj_trim_from) = adjusted_incoming(&b, &overlap);

        assert!((adj_display_from - 8859.0).abs() < 1e-9);
        // 1000 - 250 = 750 (NOT 1000 - 0.25 = 999.75 as with the units bug)
        assert!(
            (adj_trim_from - 750.0).abs() < 1e-9,
            "got {}",
            adj_trim_from
        );

        // Source-time continuity: at pw start the incoming clip must seek to
        // its compensated trim position (750ms into the source), matching
        // computeSourceTime(adjustedClip, pwStart).
        let local_at_pw_start =
            adj_trim_from + (overlap.presentation_window.start - adj_display_from);
        assert!((local_at_pw_start - 750.0).abs() < 1e-9);
    }

    /// Freeze guard: an incoming clip WITHOUT pre-roll handle must stay
    /// unadjusted. The old max(0) clamp fabricated early frames, producing a
    /// backwards jump when the post-transition normal mapping resumed.
    #[test]
    fn adjusted_incoming_freezes_when_no_handle() {
        // Clip B starts at timeline 9109 with trim.from = 0 — no handle.
        let b = make_clip("clip-b", (9109.0, 18218.0), (0.0, 9109.0));
        let a = make_clip("clip-a", (0.0, 9109.0), (0.0, 9109.0));
        let t = make_transition(500.0);
        let overlap = compute_transition_overlap(&t, Some(&a), Some(&b));

        let (adj_display_from, adj_trim_from) = adjusted_incoming(&b, &overlap);

        // Unadjusted: identity values.
        assert!((adj_display_from - b.display.from).abs() < 1e-9);
        assert!((adj_trim_from - b.trim.from).abs() < 1e-9);

        // Continuity: source time at overlapEnd via the frozen (unadjusted)
        // mapping equals the normal post-transition mapping — no rewind.
        let pw_end = overlap.presentation_window.end;
        let boundary = b.trim.from + (pw_end - adj_display_from);
        let after = b.trim.from + (pw_end - b.display.from);
        assert!((boundary - after).abs() < 1e-9);
    }

    /// With genuine handles available, behavior is unchanged: usable duration
    /// is capped by the smaller handle (shortened status when capped).
    #[test]
    fn handles_still_cap_render_window() {
        // Outgoing has only 100ms of tail media; incoming has none.
        let a = make_clip("clip-a", (0.0, 9109.0), (0.0, 9209.0));
        let b = make_clip("clip-b", (9109.0, 18218.0), (0.0, 9109.0));
        let t = make_transition(500.0);

        let overlap = compute_transition_overlap(&t, Some(&a), Some(&b));

        assert!((overlap.left_handle - 100.0).abs() < 1e-9);
        assert_eq!(
            std::format!("{:?}", overlap.render_window.status),
            "Shortened"
        );
        assert!((overlap.render_window.duration - 100.0).abs() < 1e-9);
    }

    /// Zero-duration clips with zero handles remain Unrenderable (no media and
    /// no display time on either side genuinely cannot render a transition).
    #[test]
    fn zero_media_zero_display_stays_unrenderable() {
        let a = make_clip("clip-a", (0.0, 0.0), (0.0, 0.0));
        let b = make_clip("clip-b", (0.0, 0.0), (0.0, 0.0));
        let t = make_transition(500.0);

        let overlap = compute_transition_overlap(&t, Some(&a), Some(&b));

        assert_eq!(
            std::format!("{:?}", overlap.render_window.status),
            "Unrenderable"
        );
    }

    /// Reverse flag preserves temporal endpoint continuity (p monotonic 0 -> 1:
    /// Clip A at start, Clip B at end) while inverting spatial sweep direction.
    #[test]
    fn transition_reverse_preserves_endpoints_and_inverts_spatial_sweep() {
        let a = make_clip("clip-a", (0.0, 1000.0), (0.0, 2000.0));
        let b = make_clip("clip-b", (1000.0, 2000.0), (0.0, 2000.0));
        let mut t_fwd = make_transition(400.0);
        t_fwd.reverse = false;
        let mut t_rev = make_transition(400.0);
        t_rev.reverse = true;

        let overlap_fwd = compute_transition_overlap(&t_fwd, Some(&a), Some(&b));
        let overlap_rev = compute_transition_overlap(&t_rev, Some(&a), Some(&b));

        // Center alignment: window is [800ms, 1200ms], duration 400ms.
        let ctx_start = FrameContext {
            frame_index: 0,
            time_ms: 800.0,
            fps: 30.0,
            width: 1920,
            height: 1080,
            cancellation: CancellationToken::new(),
            measurer: None,
        };
        let ctx_end = FrameContext {
            frame_index: 12,
            time_ms: 1200.0,
            fps: 30.0,
            width: 1920,
            height: 1080,
            cancellation: CancellationToken::new(),
            measurer: None,
        };
        let ctx_mid = FrameContext {
            frame_index: 3,
            time_ms: 900.0,
            fps: 30.0,
            width: 1920,
            height: 1080,
            cancellation: CancellationToken::new(),
            measurer: None,
        };

        // 1. Endpoint continuity: both forward and reverse start at 0.0 (Clip A) and end at 1.0 (Clip B)
        assert_eq!(
            compute_transition_progress(&t_fwd, &overlap_fwd, &ctx_start),
            0.0
        );
        assert_eq!(
            compute_transition_progress(&t_rev, &overlap_rev, &ctx_start),
            0.0
        );
        assert_eq!(
            compute_transition_progress(&t_fwd, &overlap_fwd, &ctx_end),
            1.0
        );
        assert_eq!(
            compute_transition_progress(&t_rev, &overlap_rev, &ctx_end),
            1.0
        );

        // At mid-frame 900ms, progress is identical (0.25)
        let p_fwd = compute_transition_progress(&t_fwd, &overlap_fwd, &ctx_mid);
        let p_rev = compute_transition_progress(&t_rev, &overlap_rev, &ctx_mid);
        assert!((p_fwd - 0.25).abs() < 1e-12);
        assert!((p_rev - 0.25).abs() < 1e-12);

        // 2. Spatial sweep inversion:
        // Wipe direction 0.0 (left-to-right) inverts to 1.0 (right-to-left)
        let mut wipe_params = std::collections::HashMap::from([("direction".to_string(), 0.0)]);
        apply_spatial_reverse("wipe", &mut wipe_params);
        assert_eq!(wipe_params.get("direction").copied(), Some(1.0));
        assert_eq!(wipe_params.get("reverse").copied(), Some(1.0));

        // Vendor motion: panel_wipe direction 3 (West) inverts to 1 (East)
        let mut vendor_params = std::collections::HashMap::from([("direction".to_string(), 3.0)]);
        apply_spatial_reverse("ocx-tr-panel-wipe", &mut vendor_params);
        assert_eq!(vendor_params.get("direction").copied(), Some(1.0));
        assert_eq!(vendor_params.get("reverse").copied(), Some(1.0));

        // Linear wipe angle 0.0 inverts to 180.0
        let mut angle_params = std::collections::HashMap::from([("angle".to_string(), 0.0)]);
        apply_spatial_reverse("ocx-linear-wipe", &mut angle_params);
        assert_eq!(angle_params.get("angle").copied(), Some(180.0));
        assert_eq!(angle_params.get("reverse").copied(), Some(1.0));

        // Non-directional transition (cross-dissolve): ONLY inserts reverse, never adds direction or angle
        let mut dissolve_params = std::collections::HashMap::from([("softness".to_string(), 0.5)]);
        apply_spatial_reverse("ocx-cross-dissolve", &mut dissolve_params);
        assert_eq!(dissolve_params.get("reverse").copied(), Some(1.0));
        assert_eq!(dissolve_params.get("softness").copied(), Some(0.5));
        assert!(
            !dissolve_params.contains_key("direction"),
            "non-directional transition must not gain direction parameter"
        );
        assert!(
            !dissolve_params.contains_key("angle"),
            "non-directional transition must not gain angle parameter"
        );
    }
}
