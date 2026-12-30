use ner_evaluation::types::{
    resolve_transition_kind, ClipType, EvaluatedEffect, EvaluatedFrame, MaskShape,
};

use crate::types::*;

/// Pure transform math for the text block-transform (v4 TRANSFORM_CONTRACT.md
/// §2.1). Given the base bbox size (final scene geometry) and the clip-level
/// scale, the transform node's output box is `base × |clip_scale|` and its
/// scale is `clip_scale`. SSAA is NOT a graph concern (Round 5): the render
/// graph describes only final scene geometry; supersampling happens entirely
/// inside the executor. Extracted so it can be unit-tested without env/GPU races.
pub fn text_transform_params(
    base_w: f64,
    base_h: f64,
    clip_scale_x: f64,
    clip_scale_y: f64,
) -> (f64, f64, f64, f64) {
    let box_w = base_w * clip_scale_x.abs();
    let box_h = base_h * clip_scale_y.abs();
    (box_w, box_h, clip_scale_x, clip_scale_y)
}

/// Builds a RenderGraph from an EvaluatedFrame with zero information loss.
/// Every field from EvaluatedClip maps to exactly one RenderNode field.
pub struct RenderGraphBuilder;

impl RenderGraphBuilder {
    /// Build the same evaluated scene with an explicit working texture
    /// contract. The legacy `build` entry point remains RGBA8 by default.
    /// Execution still checks individual FP16 node capabilities before work.
    pub fn build_with_format(
        evaluated: &EvaluatedFrame,
        width: u32,
        height: u32,
        background_color: [f32; 4],
        format: WorkingFormat,
    ) -> Result<RenderGraph, RenderGraphBuildError> {
        let mut graph = Self::build(
            evaluated, width, height, background_color, format.color_space(),
        )?;
        graph.working_format = format;
        graph.alpha_mode = format.alpha_mode();
        Ok(graph)
    }

    /// Build the complete render graph for one evaluated frame.
    /// width/height: output canvas dimensions.
    /// background_color: RGBA [0..1] for the clear color.
    /// color_space: working color space for the render pipeline.
    ///
    /// Returns a typed error instead of panicking when the frame cannot be
    /// built honestly — a BETWEEN transition without its partner, or a
    /// transition kind the renderer does not know. The caller holds its last
    /// complete frame and reports the error.
    pub fn build(
        evaluated: &EvaluatedFrame,
        width: u32,
        height: u32,
        background_color: [f32; 4],
        color_space: ColorSpace,
    ) -> Result<RenderGraph, RenderGraphBuildError> {
        let mut nodes: Vec<RenderNode> = Vec::new();
        let mut node_counter: u64 = 0;

        let mut next_id = || -> String {
            node_counter += 1;
            format!("__node_{}", node_counter)
        };

        // Track clip IDs consumed by non-dissolve transition pairs
        let mut consumed_by_transition: std::collections::HashSet<&str> =
            std::collections::HashSet::new();

        // For each visible clip, build a chain: source → transform → crop → masks → effects → composite_layer
        let mut layers: Vec<CompositeLayer> = Vec::new();

        for clip in &evaluated.clips {
            if !clip.visible {
                continue;
            }

            // Audio is mixed from the snapshot by the audio pipeline. It has
            // no visual contribution: `build_clip_source` would otherwise emit
            // a full-canvas transparent SolidColor and an extra composite
            // layer for every frame.
            if clip.clip_type == ClipType::Audio {
                continue;
            }

            // Skip clips already consumed by a non-dissolve transition pair
            if consumed_by_transition.contains(clip.clip_id.as_str()) {
                continue;
            }

            // Determine effective opacity (compositing opacity * transition_opacity)
            let effective_opacity = clip.compositing.opacity * clip.transition_opacity;

            // Skip fully transparent clips
            if effective_opacity <= 0.0 && clip.effects.is_empty() && !clip.is_adjustment {
                continue;
            }

            // ── Transition handling ───────────────────────────────────────
            // Paired transitions, including cross-dissolves, produce one
            // Transition output. Additive dissolve retains its separate
            // additive-layer route. Edge placements use opaque black.
            //
            // Invariant: BETWEEN → exactly one Transition node with two
            // non-SolidColor inputs. IN/OUT → exactly one Transition node with
            // one real clip input and one SolidColor black input.
            if let Some(ref trans_kind) = clip.transition_kind {
                // BETWEEN clips carry a pair ID; edge clips carry None
                // (see evaluation/src/transition_eval.rs). Never infer BETWEEN
                // vs edge by whether the lookup succeeded — a BETWEEN whose
                // pair clip is missing from evaluated.clips must fail loudly.
                let is_between = clip.transition_pair_clip_id.is_some();

                // Find the paired clip when this is BETWEEN
                let paired = if is_between {
                    let expect_id = clip.transition_pair_clip_id.as_ref().unwrap();
                    match evaluated.clips.iter().find(|c| c.clip_id == *expect_id) {
                        Some(found) => Some(found),
                        None => {
                            // BETWEEN must always pair two real clip render
                            // chains — never opaque-black or transparent
                            // placeholders. If the evaluator claimed this clip
                            // participates in a BETWEEN transition but its pair
                            // clip is not in the evaluated frame (e.g. the
                            // pair was culled as invisible), the transition
                            // window visibility is broken and the export would
                            // otherwise produce a black/transparent hole.
                            //
                            // This used to `panic!`, which killed the live
                            // render worker outright. It is a TYPED error
                            // now: the preview holds its last complete frame
                            // and reports the problem.
                            return Err(RenderGraphBuildError::MissingTransitionPair {
                                transition_id: clip.clip_id.clone(),
                                kind: trans_kind.clone(),
                                expected_pair: expect_id.clone(),
                                missing_clip_id: clip.clip_id.clone(),
                                frame_index: evaluated.frame_index,
                                time_ms: evaluated.time_ms,
                            });
                        }
                    }
                } else {
                    None
                };

                // Build the clip's own source chain (using only compositing opacity, not transition opacity)
                // For BETWEEN the second side is a REAL clip; for IN/OUT it's OPAQUE BLACK.
                // Do this BEFORE the BETWEEN branch so clip_rect is available.
                let (clip_source, clip_rect) = build_clip_source(
                    clip,
                    &mut nodes,
                    &mut next_id,
                    width,
                    height,
                    clip.compositing.opacity,
                );
                let (clip_final, _) =
                    build_mask_chain(&clip_source, None, clip, &mut nodes, &mut next_id);

                // Preserve the outgoing side's placement so the transition isn't
                // stretched full-canvas for PIP/scaled clips (debug_assert in
                // render_composite guards this hazard).
                let mut transition_dest_rect = clip_rect;
                // G1 (PREV-001): the incoming side's own dest rect, carried
                // on the Transition node so the executor can place each
                // side at its own geometry (canvas-space blend) instead of
                // conforming both to the outgoing rect.
                let mut incoming_side_rect: Option<LayerRect> = None;

                let (outgoing_final, incoming_final) = if let Some(paired) = paired {
                    // ── BETWEEN: both sides are real clips ──
                    // Deterministic A/B assignment: use the role flag stamped by
                    // evaluate_transitions so vec order (z_index / insertion) can
                    // never swap sides — matches preview's explicit A=outgoing.
                    // Guard: never emit a second Transition for the same pair —
                    // the second clip is consumed by the first.
                    consumed_by_transition.insert(paired.clip_id.as_str());
                    let (incoming_source, incoming_rect) = build_clip_source(
                        paired,
                        &mut nodes,
                        &mut next_id,
                        width,
                        height,
                        paired.compositing.opacity,
                    );
                    let incoming_masked =
                        build_mask_chain(&incoming_source, None, paired, &mut nodes, &mut next_id)
                            .0;
                    // The transition layer should be placed at the outgoing side's
                    // rect (the clip that defines the transition's window). When
                    // the builder visited the incoming side first (swapped sides),
                    // the outgoing rect lives in incoming_rect.
                    if clip.transition_is_incoming {
                        transition_dest_rect = incoming_rect;
                        incoming_side_rect = clip_rect;
                        (incoming_masked, clip_final)
                    } else {
                        // clip is outgoing — its rect already in transition_dest_rect
                        incoming_side_rect = incoming_rect;
                        (clip_final, incoming_masked)
                    }
                } else {
                    // ── Edge placement (IN / OUT): the second side is OPAQUE BLACK,
                    // mirroring the preview's WebGL compositor
                    // (webgl-transition-compositor.tsx:1311 fills #000000).
                    // A transparent blank would let the background bleed through.
                    // IN: the clip itself is the INCOMING side (B) — black is A.
                    // This branch is ONLY reached when transition_pair_clip_id is
                    // None (i.e. the evaluator explicitly marked edge placement).
                    debug_assert!(!is_between, "edge branch must not be reached for BETWEEN");
                    let black_id = next_id();
                    nodes.push(RenderNode::SolidColor {
                        node_id: black_id.clone(),
                        color: [0.0, 0.0, 0.0, 1.0],
                        width: width as f32,
                        height: height as f32,
                    });
                    if clip.transition_is_incoming {
                        (black_id, clip_final)
                    } else {
                        (clip_final, black_id)
                    }
                };

                let trans_id = next_id();
                // An UNKNOWN kind is a typed error, not a cross-dissolve.
                //
                // The retired code degraded to `FALLBACK_TRANSITION_KIND`
                // ("cross-dissolve") with a loud log. That published a
                // DIFFERENT transition than the user chose, and it looked
                // like it worked — the exact "silent wrong fallback" the
                // contract forbids. The caller holds its last complete frame
                // and reports the error instead.
                let resolved_kind = match resolve_transition_kind(trans_kind) {
                    Some(k) => k,
                    None => {
                        return Err(RenderGraphBuildError::UnsupportedTransitionKind {
                            transition_id: clip.clip_id.clone(),
                            kind: trans_kind.clone(),
                            frame_index: evaluated.frame_index,
                            time_ms: evaluated.time_ms,
                        });
                    }
                };
                // G1: normalize full-canvas rects to None per side (visually
                // identical, preserves golden graph shapes). Edge placements
                // (paired == None) deliberately carry the clip rect on BOTH
                // sides so the executor keeps the legacy max-target path —
                // canvas-space placement there would paint the black edge
                // side across the whole canvas outside the clip rect.
                let normalize_rect = |r: Option<LayerRect>| -> Option<LayerRect> {
                    match r {
                        Some(r)
                            if r.x == 0.0
                                && r.y == 0.0
                                && (r.width as u32) == width
                                && (r.height as u32) == height =>
                        {
                            None
                        }
                        other => other,
                    }
                };
                let node_dest_rect_a = normalize_rect(transition_dest_rect);
                let node_dest_rect_b = if paired.is_some() {
                    normalize_rect(incoming_side_rect)
                } else {
                    node_dest_rect_a
                };

                nodes.push(RenderNode::Transition {
                    node_id: trans_id.clone(),
                    input_a: Port::new(&outgoing_final),
                    input_b: Port::new(&incoming_final),
                    progress: clip.transition_progress.max(0.0).min(1.0),
                    kind: resolved_kind.to_string(),
                    params: clip.transition_params.clone(),
                    dest_rect_a: node_dest_rect_a,
                    dest_rect_b: node_dest_rect_b,
                });

                // Keep dest_rect byte-stable for full-canvas transitions (None and
                // Some(0,0,canvas) are visually identical — None preserves the
                // existing golden graph shapes). Differing side rects mean the
                // executor blends in canvas space, so the layer covers the
                // whole canvas (None); equal rects keep the legacy placement.
                let dest_rect = if node_dest_rect_a == node_dest_rect_b {
                    node_dest_rect_a
                } else {
                    None
                };
                layers.push(CompositeLayer {
                    input: Port::new(&trans_id),
                    blend_mode: clip.compositing.blend_mode,
                    opacity: 1.0,
                    z_index: clip.z_index,
                    dest_rect,
                    blend_mode_param: clip.compositing.blend_mode_param,
                    ..CompositeLayer::default()
                });
                continue;
            }

            // Build source node for this clip (REND-N1: source nodes carry 1.0
            // opacity; CompositeLayer below carries effective_opacity once).
            let (source_node_id, source_rect) = build_clip_source(
                clip,
                &mut nodes,
                &mut next_id,
                width,
                height,
                1.0,
            );

            // Add mask node if clip has masks
            let (final_node_id, final_rect) =
                build_mask_chain(&source_node_id, source_rect, clip, &mut nodes, &mut next_id);

            // Add to composite layers
            // Additive-dissolve marks the incoming layer with `additive_blend`;
            // the render graph must turn that into an additive blend mode so
            // the GPU compositor matches the CPU reference (A + B*progress).
            let layer_blend_mode = if clip.additive_blend {
                BlendMode::LinearDodge
            } else {
                clip.compositing.blend_mode
            };
            layers.push(CompositeLayer {
                input: Port::new(&final_node_id),
                blend_mode: layer_blend_mode,
                opacity: effective_opacity as f64,
                z_index: clip.z_index,
                dest_rect: final_rect,
                // A masked clip produces transparency where the mask excludes
                // coverage; the compositor must seed the background behind it.
                source_has_alpha: !clip.masks.is_empty(),
                blend_mode_param: clip.compositing.blend_mode_param,
                // The incoming additive-dissolve layer must sort ABOVE its
                // outgoing partner so the outgoing clip is the opaque seed
                // (see CompositeLayer::order_rank). Ordinary layers stay 0.
                order_rank: u8::from(clip.additive_blend),
                ..CompositeLayer::default()
            });
        }

        // Sort layers by z_index, then by the dissolve ordering tiebreaker.
        // The tiebreaker only separates the incoming additive layer from its
        // same-band peers; every other collision keeps its prior (stable)
        // insertion order, so unrelated tracks are never reordered.
        layers.sort_by_key(|l| (l.z_index, l.order_rank));

        // An empty scene must still composite the project background. A
        // zero-layer Composite fails graph validation ("Composite node '…' has
        // no layers") and drops the WHOLE frame to the CPU fallback — a
        // spurious mid-playback switch. Seed one full-canvas SolidColor layer
        // with the project background instead, so the GPU path renders the
        // correct clear and the graph stays valid. The layer is a plain
        // full-canvas, no-placement entry, so the compositor's opaque seed copy
        // writes exactly the background.
        if layers.is_empty() {
            let bg_id = next_id();
            nodes.push(RenderNode::SolidColor {
                node_id: bg_id.clone(),
                color: background_color,
                width: width as f32,
                height: height as f32,
            });
            layers.push(CompositeLayer {
                input: Port::new(&bg_id),
                opacity: 1.0,
                ..CompositeLayer::default()
            });
        }

        // Create the composite node
        let composite_id = next_id();
        nodes.push(RenderNode::Composite {
            node_id: composite_id.clone(),
            layers,
        });

        // Global grading post-pass (only inserted when enabled; a disabled
        // grading block must never appear in the graph so existing golden
        // graph shapes stay stable).
        let pre_output_id = if evaluated.global_grading.enabled {
            let grading_id = next_id();
            nodes.push(RenderNode::GlobalGrading {
                node_id: grading_id.clone(),
                input: Port::new(&composite_id),
                params: evaluated.global_grading.clone(),
            });
            grading_id
        } else {
            composite_id.clone()
        };

        // Create the output node
        let output_id = next_id();
        nodes.push(RenderNode::Output {
            node_id: output_id.clone(),
            input: Port::new(&pre_output_id),
        });

        // Phase D4 invariant: every RenderNode::Text must carry the verbatim
        // IR-derived EvaluatedTypography of its source clip. Catches any
        // future re-synthesis/projection drift at the moment the graph is
        // built, with a field-level diagnostic.
        assert_renderer_input_matches_ir(&nodes, evaluated);

        Ok(RenderGraph {
            nodes,
            output_node: output_id,
            frame_width: width,
            frame_height: height,
            background_color,
            working_format: WorkingFormat::Rgba8Srgb,
            alpha_mode: AlphaMode::Straight,
            color_space,
        })
    }
}

fn map_effect(effect: &EvaluatedEffect) -> EffectOp {
    EffectOp {
        effect_id: effect.effect_id.clone(),
        kind: effect.kind.clone(),
        params: effect.params.clone(),
        pipeline_stage: effect.pipeline_stage,
        masks: effect.masks.iter().map(mask_to_params).collect(),
    }
}

/// Canonical mask model -> renderer mask params. Same conversion the clip
/// opacity-mask chain uses (build_mask_chain), so effect masks inherit the
/// exact same geometry/feather/expansion/inversion semantics.
fn mask_to_params(m: &ner_evaluation::types::Mask) -> MaskParams {
    MaskParams {
        shape: match m.mask_type {
            MaskShape::Oval => crate::types::MaskShape::Oval,
            MaskShape::Rectangle => crate::types::MaskShape::Rectangle,
            MaskShape::Custom => crate::types::MaskShape::Custom,
        },
        x: m.x,
        y: m.y,
        width: m.width,
        height: m.height,
        rotation: m.rotation,
        inverted: m.inverted,
        combine: m.combine,
        feather_norm: m.feather_norm,
        corner_radius: m.corner_radius,
        opacity: m.opacity,
        expansion_norm: m.expansion_norm,
        points: m.points.clone(),
        matte: m.matte.clone(),
    }
}

/// Phase D4 invariant: every `RenderNode::Text` must carry the EXACT
/// IR-derived `EvaluatedTypography` produced by the evaluator for its source
/// clip (matched via `clip_id`). This is the single RendererInput for
/// typography; it must be byte-identical to what the Evaluator emitted. Any
/// drift means something re-synthesised, projected or edited the typography
/// between Evaluator and renderer — forbidden by the unified render contract.
/// On drift this panics with the field-level diagnostic naming every diverging
/// key and its evaluator-vs-renderer value (built by `validate_renderer_input`).
pub fn assert_renderer_input_matches_ir(
    nodes: &[RenderNode],
    evaluated: &ner_evaluation::types::EvaluatedFrame,
) {
    if let Err(err) = crate::validate::validate_renderer_input(nodes, evaluated) {
        panic!("[RENDERER_INPUT] {}", err);
    }
}

/// Build the source node chain for a clip (media → crop → transform → effects, or solid color, or text).
/// Returns the final node ID plus the destination rect the composite should
/// place it at. `None` means "cover the whole canvas" (the pre-placement
/// default).
///
/// Media geometry is resolved HERE, once (TRANSFORM_CONTRACT.md §2.1/§6):
/// - The Transform node's `x`/`y` is the **resolved box-local pivot** — the
///   anchor point's position in the transform output texture's pixel space
///   (`anchor * (source × scale)`). The GPU transform shader consumes this
///   directly; it never derives placement from the anchor.
/// - The composite layer's `dest_rect` carries the **object's top-left
///   position** (`transform.x/y`) plus the box size, so both renderers place
///   the box at the same rect.
fn build_clip_source(
    clip: &ner_evaluation::types::EvaluatedClip,
    nodes: &mut Vec<RenderNode>,
    next_id: &mut impl FnMut() -> String,
    width: u32,
    height: u32,
    opacity: f64,
) -> (String, Option<LayerRect>) {
    match clip.clip_type {
        ClipType::Video | ClipType::Image => {
            if let Some(ref media) = clip.media {
                // Approved semantics (R0-B1): effects run in SOURCE space on
                // the decoded frame, then crop, then the geometric transform.
                // This mirrors the CPU renderer (`render_media_clip` applies
                // effects to the decoded frame before `composite_clip` samples
                // crop+transform), so CPU and GPU execute one ordering contract.
                let media_id = next_id();
                nodes.push(RenderNode::Media {
                    node_id: media_id.clone(),
                    src: media.src.clone(),
                    provider_key: media.provider_key.clone(),
                    local_time_ms: media.local_time_ms,
                    width: media.width as f32,
                    height: media.height as f32,
                    temporal_blend: None,
                });
                let mut chain_id = media_id;
                if !clip.effects.is_empty() {
                    let effects_id = next_id();
                    nodes.push(RenderNode::EffectStack {
                        node_id: effects_id.clone(),
                        input: Port::new(&chain_id),
                        effects: clip.effects.iter().map(map_effect).collect(),
                    });
                    chain_id = effects_id;
                }
                if let Some(ref crop_val) = clip.crop {
                    let crop_id = next_id();
                    nodes.push(RenderNode::Crop {
                        node_id: crop_id.clone(),
                        input: Port::new(&chain_id),
                        top: crop_val.top,
                        right: crop_val.right,
                        bottom: crop_val.bottom,
                        left: crop_val.left,
                    });
                    chain_id = crop_id;
                }
                let media_or_crop_id = chain_id;

                // v4 media transform resolution (TRANSFORM_CONTRACT.md §2.1):
                // the media layout box is `source × scale`; its top-left is the
                // object position `(transform.x, transform.y)`. The transform
                // output texture is the rotated AABB of the scaled box about
                // `anchor × source_size`. This matches the DOM preview
                // and fixes the clipping/jumping for rotated/scaled clips.
                //
                // ── Raster-space contract (Half preview) ──
                // Same rule as the CPU renderer (`composite_clip`): the clip
                // placement (`transform.x/y`) arrives in raster space, but
                // `media.width/height` (source dims for sampling) and the
                // unitless factors do not. The Transform node therefore
                // carries the raster factor the layout box already encodes, so
                // its output texture AND the destination rect are raster-sized
                // (the Half path does ~1/4 of the pixel work); sampling still
                // addresses the full source via unchanged `source_width/height`
                // and the source-space pivot. At Full the factor is exactly
                // 1.0 and this block reduces to the historical math.
                let src_w_f = media.width;
                let src_h_f = media.height;
                let raster_s = ner_evaluation::raster_scale::media_raster_factor(clip);
                let node_sx = clip.transform.scale_x * raster_s;
                let node_sy = clip.transform.scale_y * raster_s;
                let box_w = (src_w_f * node_sx.abs()).max(0.001);
                let box_h = (src_h_f * node_sy.abs()).max(0.001);
                let needs_aabb = clip.transform.rotate.abs() > 0.001
                    || (clip.transform.scale_x - 1.0).abs() > 1e-6
                    || (clip.transform.scale_y - 1.0).abs() > 1e-6
                    || clip.transform.anchor_x != 0.0
                    || clip.transform.anchor_y != 0.0;
                let (transform_id, _tex_w, _tex_h, media_rect) = if needs_aabb {
                    let px_pivot = clip.transform.anchor_x * src_w_f;
                    let py_pivot = clip.transform.anchor_y * src_h_f;
                    let abs_sx = node_sx.abs().max(0.0001);
                    let abs_sy = node_sy.abs().max(0.0001);
                    let rad = clip.transform.rotate.to_radians();
                    let rc = rad.cos();
                    let rs = rad.sin();
                    let corners = [
                        (0.0f64, 0.0f64),
                        (src_w_f, 0.0),
                        (0.0, src_h_f),
                        (src_w_f, src_h_f),
                    ];
                    let mut min_x = f64::MAX;
                    let mut min_y = f64::MAX;
                    let mut max_x = f64::MIN;
                    let mut max_y = f64::MIN;
                    for (cx_, cy_) in corners {
                        let rx_ = (cx_ - px_pivot) * abs_sx;
                        let ry_ = (cy_ - py_pivot) * abs_sy;
                        let qx = rx_ * rc - ry_ * rs;
                        let qy = rx_ * rs + ry_ * rc;
                        min_x = min_x.min(qx);
                        max_x = max_x.max(qx);
                        min_y = min_y.min(qy);
                        max_y = max_y.max(qy);
                    }
                    let out_w = (max_x - min_x).max(1.0).floor().max(1.0);
                    let out_h = (max_y - min_y).max(1.0).floor().max(1.0);
                    // Pivot in output texture space is at -min (output-local).
                    let out_pivot_x = -min_x;
                    let out_pivot_y = -min_y;
                    let tid = next_id();
                    nodes.push(RenderNode::Transform {
                        node_id: tid.clone(),
                        input: Port::new(&media_or_crop_id),
                        x: out_pivot_x,
                        y: out_pivot_y,
                        scale_x: node_sx,
                        scale_y: node_sy,
                        rotate: clip.transform.rotate,
                        anchor_x: clip.transform.anchor_x,
                        anchor_y: clip.transform.anchor_y,
                        flip_x: clip.transform.flip_x,
                        flip_y: clip.transform.flip_y,
                        source_width: media.width as f32,
                        source_height: media.height as f32,
                    });
                    let pivot_cx = clip.transform.x + px_pivot * raster_s;
                    let pivot_cy = clip.transform.y + py_pivot * raster_s;
                    let org_x = pivot_cx + min_x;
                    let org_y = pivot_cy + min_y;
                    (
                        tid,
                        out_w,
                        out_h,
                        Some(LayerRect {
                            x: org_x,
                            y: org_y,
                            width: out_w,
                            height: out_h,
                        }),
                    )
                } else {
                    let pivot_x = clip.transform.anchor_x * src_w_f;
                    let pivot_y = clip.transform.anchor_y * src_h_f;
                    let tid = next_id();
                    nodes.push(RenderNode::Transform {
                        node_id: tid.clone(),
                        input: Port::new(&media_or_crop_id),
                        x: pivot_x,
                        y: pivot_y,
                        scale_x: node_sx,
                        scale_y: node_sy,
                        rotate: clip.transform.rotate,
                        anchor_x: clip.transform.anchor_x,
                        anchor_y: clip.transform.anchor_y,
                        flip_x: clip.transform.flip_x,
                        flip_y: clip.transform.flip_y,
                        source_width: media.width as f32,
                        source_height: media.height as f32,
                    });
                    let tex_w = (box_w.max(1.0).floor()).max(1.0);
                    let tex_h = (box_h.max(1.0).floor()).max(1.0);
                    (
                        tid,
                        tex_w,
                        tex_h,
                        Some(LayerRect {
                            x: clip.transform.x,
                            y: clip.transform.y,
                            width: tex_w,
                            height: tex_h,
                        }),
                    )
                };

                // Effects already ran in source space above; the transform is
                // the tail of the media chain.
                (transform_id, media_rect)
            } else {
                let blank_id = next_id();
                nodes.push(RenderNode::SolidColor {
                    node_id: blank_id.clone(),
                    color: [0.0, 0.0, 0.0, 0.0],
                    width: width as f32,
                    height: height as f32,
                });
                (blank_id, None)
            }
        }

        ClipType::Text | ClipType::Caption => {
            if let Some(ref typo) = clip.typography {
                let text_id = next_id();

                // OBSERVATIONAL ONLY: what the builder received from the
                // evaluator for this text/caption clip.
                if ner_evaluation::diag::diag_enabled() {
                    ner_evaluation::diag::log_stage_rows(
                        "RenderGraphInput",
                        &clip.clip_id,
                        &ner_evaluation::diag::typography_rows(typo),
                    );
                }

                // ── Canonical bounding box (computed by the builder) ──
                // The evaluator/builder is the ONLY stage allowed to compute
                // semantic layout. The executor rasterizes ONLY this region.
                // Per-word block bounds come from the renderer's canonical
                // helper (covers resolved padding/border, folded static +
                // animated transforms, shadow/stroke/glow layers, rotation
                // over-extent and blur) so the raster texture never clips an
                // effect pixel.
                let (bx0, by0, bx1, by1) = typo.words.iter().fold(
                    (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
                    |(x0, y0, x1, y1), w| {
                        let b = ner_evaluation::text_renderer::word_block_bounds_for_trace(w, typo);
                        (x0.min(b.0), y0.min(b.1), x1.max(b.2), y1.max(b.3))
                    },
                );
                // Boxed caption modes paint one container background spanning
                // the words; its padding/border must fit inside the raster bbox
                // or the group box gets clipped at the texture edge.
                let (gx0, gy0, gx1, gy1) = if let Some(gb) = &typo.caption_group_box {
                    let border = gb.border.map(|b| b.width).unwrap_or(0.0);
                    let shadow_pad = gb.shadow.map_or(0.0, |s| s.blur * 1.5);
                    let shadow_off_x = gb.shadow.map_or(0.0, |s| s.x.abs());
                    let shadow_off_y = gb.shadow.map_or(0.0, |s| s.y.abs());
                    (
                        bx0 - gb.padding_x - border - 2.0 - shadow_pad - shadow_off_x,
                        by0 - gb.padding_y - border - 2.0 - shadow_pad - shadow_off_y,
                        bx1 + gb.padding_x + border + 2.0 + shadow_pad + shadow_off_x,
                        by1 + gb.padding_y + border + 2.0 + shadow_pad + shadow_off_y,
                    )
                } else {
                    (bx0, by0, bx1, by1)
                };
                // Rotation over-extent BEFORE canvas clamping (CPU parity):
                // a rotated clip samples raster content outside the unrotated
                // bbox. Expanding the bounds by that margin first keeps the
                // rotated background box's edges/corners inside the texture
                // instead of cut off at the clamp.
                let rot_pad = if clip.transform.rotate.abs() > 1e-6 {
                    let rad = clip.transform.rotate.to_radians();
                    let ex = (bx1 - bx0) * 0.5;
                    let ey = (by1 - by0) * 0.5;
                    let nx = ex * rad.cos().abs() + ey * rad.sin().abs();
                    let ny = ex * rad.sin().abs() + ey * rad.cos().abs();
                    (nx - ex).max(ny - ey)
                } else {
                    0.0
                };
                let (gx0, gy0, gx1, gy1) =
                    (gx0 - rot_pad, gy0 - rot_pad, gx1 + rot_pad, gy1 + rot_pad);
                // UNCLAMPED content box: at the editor's "Top" position preset
                // the block is partially negative-y (the DOM preview simply
                // clips it at the viewport edge). Clamping here cut the box
                // top rows and re-pivoted the transform about the clamped
                // origin ("glued/deformed box" in the export). The executor
                // rasterizes bbox-local content, so a negative origin is
                // fine; the composite clips to the canvas.
                let bounds = (gx0, gy0, gx1, gy1);
                // `bounds` is the FINAL scene geometry (base). SSAA is a renderer
                // concern handled entirely inside the executor (Round 5) — the
                // graph must never multiply geometry by a raster-scale factor.

                // OBSERVATIONAL ONLY: what the builder emitted onto
                // RenderNode::Text (the full resolved EvaluatedTypography).
                if ner_evaluation::diag::diag_enabled() {
                    ner_evaluation::diag::log_stage_rows(
                        "RenderGraphOutput",
                        &clip.clip_id,
                        &ner_evaluation::diag::text_node_rows_full(typo),
                    );
                }

                // ── Property trace: RenderGraph stage (always-on) ──
                // Re-check every canonical path already resolved for this clip
                // still exists on the node (the EvaluatedTypography carriers) —
                // the "disappeared" detector.
                ner_evaluation::diag::trace_render_graph(&clip.clip_id, typo);

                nodes.push(RenderNode::Text {
                    node_id: text_id.clone(),
                    clip_id: clip.clip_id.clone(),
                    typography: typo.clone(),
                    position_x: clip.transform.x,
                    position_y: clip.transform.y,
                    opacity: opacity,
                    bounds,
                });

                // ── Clip-level block transform (v4 TRANSFORM_CONTRACT.md §2.1) ──
                // Media clips always get a Transform node; text clips get one only
                // when the block transform is non-identity (scale/rotate/flip), so
                // existing identity-text graph shapes stay stable. The source is
                // the rasterized text bbox texture; the transform maps it exactly
                // like media maps its frame: output box = bbox × |scale|, pivot in
                // output px = anchor × bbox (UNSCALED — the fixed point, identical
                // to the media builder), and dest = bbox top-left + scaled box
                // size. At identity the output texture equals the raster bbox
                // placed at its own top-left, i.e. the previous direct placement.
                let bw = bounds.2 - bounds.0;
                let bh = bounds.3 - bounds.1;
                let needs_block_transform = (clip.transform.scale_x - 1.0).abs() > 1e-6
                    || (clip.transform.scale_y - 1.0).abs() > 1e-6
                    || clip.transform.rotate.abs() > 1e-6
                    || clip.transform.flip_x
                    || clip.transform.flip_y;

                if needs_block_transform && bw > 0.0 && bh > 0.0 {
                    // Output window = the transformed content's AABB (DOM
                    // parity, mirrors the CPU composite_block_transform): the
                    // content corners are mapped through the forward
                    // similarity transform (scale*rotate about the pivot) and
                    // the output box is their bounding box. The old
                    // `source x |scale|` window was top-left anchored, which
                    // cropped the content on one side and filled the other
                    // with clamp-to-edge junk whenever anchor != 0 or scale
                    // moved the content out of the box (the "glued box" at
                    // the Top position).
                    let px_pivot = clip.transform.anchor_x * bw;
                    let py_pivot = clip.transform.anchor_y * bh;
                    let rad = clip.transform.rotate.to_radians();
                    let (rc, rs) = (rad.cos(), rad.sin());
                    let abs_sx = clip.transform.scale_x.abs();
                    let abs_sy = clip.transform.scale_y.abs();
                    let corners = [(0.0f64, 0.0f64), (bw, 0.0), (0.0, bh), (bw, bh)];
                    let (mut min_x, mut min_y, mut max_x, mut max_y) =
                        (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
                    for &(cx_, cy_) in &corners {
                        let rx_ = (cx_ - px_pivot) * abs_sx;
                        let ry_ = (cy_ - py_pivot) * abs_sy;
                        let qx = rx_ * rc - ry_ * rs;
                        let qy = rx_ * rs + ry_ * rc;
                        min_x = min_x.min(qx);
                        max_x = max_x.max(qx);
                        min_y = min_y.min(qy);
                        max_y = max_y.max(qy);
                    }
                    let out_w = ((max_x - min_x).max(1.0)).floor().max(1.0);
                    let out_h = ((max_y - min_y).max(1.0)).floor().max(1.0);
                    // Pivot in OUTPUT pixel space: the mapped corners are
                    // pivot-RELATIVE, so the pivot sits at (−min_x, −min_y)
                    // inside the AABB window (the executor passes it to the
                    // shader as `params.position`; the shader's source
                    // reference stays `anchor × source_size`).
                    let pivot_x = -min_x;
                    let pivot_y = -min_y;

                    // Approved semantics (R0-B1): clip effects run in SOURCE
                    // space on the rasterized text, then the block transform
                    // (mirrors the media arm and the CPU transformed-text path).
                    let mut chain_id = text_id.clone();
                    if !clip.effects.is_empty() {
                        let effects_id = next_id();
                        nodes.push(RenderNode::EffectStack {
                            node_id: effects_id.clone(),
                            input: Port::new(&chain_id),
                            effects: clip.effects.iter().map(map_effect).collect(),
                        });
                        chain_id = effects_id;
                    }
                    let transform_id = next_id();
                    nodes.push(RenderNode::Transform {
                        node_id: transform_id.clone(),
                        input: Port::new(&chain_id),
                        x: pivot_x,
                        y: pivot_y,
                        scale_x: clip.transform.scale_x,
                        scale_y: clip.transform.scale_y,
                        rotate: clip.transform.rotate,
                        anchor_x: clip.transform.anchor_x,
                        anchor_y: clip.transform.anchor_y,
                        flip_x: clip.transform.flip_x,
                        flip_y: clip.transform.flip_y,
                        source_width: bw as f32,
                        source_height: bh as f32,
                    });

                    let transform_rect = {
                        // The output texture's top-left on the canvas: the
                        // pivot must land at canvas `bounds.0 + anchor×bw`,
                        // so the texture origin = pivot_canvas −
                        // pivot_in_output = bounds.0 + px_pivot + min_x (the
                        // rotation/scale AABB offset). Flips mirror the
                        // source onto itself and do not change the box.
                        LayerRect {
                            x: bounds.0 + px_pivot + min_x,
                            y: bounds.1 + py_pivot + min_y,
                            width: out_w,
                            height: out_h,
                        }
                    };
                    (transform_id, Some(transform_rect))
                } else {
                    // Clip effects on an identity-transform text clip.
                    if !clip.effects.is_empty() {
                        let effects_id = next_id();
                        nodes.push(RenderNode::EffectStack {
                            node_id: effects_id.clone(),
                            input: Port::new(&text_id),
                            effects: clip.effects.iter().map(map_effect).collect(),
                        });
                        let dest = LayerRect {
                            x: bounds.0,
                            y: bounds.1,
                            width: bounds.2 - bounds.0,
                            height: bounds.3 - bounds.1,
                        };
                        return (effects_id, Some(dest));
                    }
                    let dest = LayerRect {
                        x: bounds.0,
                        y: bounds.1,
                        width: bounds.2 - bounds.0,
                        height: bounds.3 - bounds.1,
                    };
                    (text_id, Some(dest))
                }
            } else {
                let blank_id = next_id();
                nodes.push(RenderNode::SolidColor {
                    node_id: blank_id.clone(),
                    color: [0.0, 0.0, 0.0, 0.0],
                    width: width as f32,
                    height: height as f32,
                });
                (blank_id, None)
            }
        }

        ClipType::ColorMatte => {
            let color = clip.colormatte_color.unwrap_or([0, 0, 0, 255]);
            let t = &clip.transform;
            let matte_id = next_id();
            nodes.push(RenderNode::SolidColor {
                node_id: matte_id.clone(),
                color: [
                    color[0] as f32 / 255.0,
                    color[1] as f32 / 255.0,
                    color[2] as f32 / 255.0,
                    color[3] as f32 / 255.0 * opacity as f32,
                ],
                width: width as f32,
                height: height as f32,
            });

            // Legacy fast path — identity transform at the origin with NO
            // effects keeps the exact historical graph shape (bare full-canvas
            // SolidColor, no placement rect) so certified goldens stay
            // byte-stable. Any effect or transform takes the structured path.
            let scale_rot_identity = (t.scale_x - 1.0).abs() < 1e-6
                && (t.scale_y - 1.0).abs() < 1e-6
                && t.rotate.abs() < 1e-6
                && !t.flip_x
                && !t.flip_y;
            if scale_rot_identity && t.x == 0.0 && t.y == 0.0 && clip.effects.is_empty() {
                return (matte_id, None);
            }

            // v4 media transform resolution (TRANSFORM_CONTRACT.md §2.1) — a
            // color matte is a full-canvas SOURCE box transformed exactly like
            // media: layout box = `source × scale`, its top-left is the object
            // position `(transform.x, transform.y)`, and the pivot (fixed point
            // of scale/rotate) is `anchor × source_size` in unscaled texture
            // space. Without this node the composite placed the matte full-
            // canvas and silently ignored every clip transform.
            let src_w = width as f64;
            let src_h = height as f64;

            // Effects and transforms compose in the approved order (R0-B1):
            //   SolidColor → [EffectStack] → [Transform when non-identity] → rect
            // mirroring the media arm (effects in source space first, as the
            // CPU colormatte path does on its full-canvas scratch).
            let mut tail = matte_id.clone();

            if !clip.effects.is_empty() {
                let effects_id = next_id();
                nodes.push(RenderNode::EffectStack {
                    node_id: effects_id.clone(),
                    input: Port::new(&tail),
                    effects: clip.effects.iter().map(map_effect).collect(),
                });
                tail = effects_id;
            }

            if !scale_rot_identity {
                let pivot_x = clip.transform.anchor_x * src_w;
                let pivot_y = clip.transform.anchor_y * src_h;
                let transform_id = next_id();
                nodes.push(RenderNode::Transform {
                    node_id: transform_id.clone(),
                    input: Port::new(&tail),
                    x: pivot_x,
                    y: pivot_y,
                    scale_x: clip.transform.scale_x,
                    scale_y: clip.transform.scale_y,
                    rotate: clip.transform.rotate,
                    anchor_x: clip.transform.anchor_x,
                    anchor_y: clip.transform.anchor_y,
                    flip_x: clip.transform.flip_x,
                    flip_y: clip.transform.flip_y,
                    source_width: src_w as f32,
                    source_height: src_h as f32,
                });
                tail = transform_id;
            }

            // Placement rect: the exact rendered texture size so the composite
            // maps 1:1 (executor floors to integer dims); full canvas for the
            // untransformed case.
            let needs_transform = !scale_rot_identity;
            let box_w = if needs_transform {
                src_w * clip.transform.scale_x.abs()
            } else {
                src_w
            };
            let box_h = if needs_transform {
                src_h * clip.transform.scale_y.abs()
            } else {
                src_h
            };
            let tex_w = (box_w.max(1.0).floor()).max(1.0);
            let tex_h = (box_h.max(1.0).floor()).max(1.0);
            let matte_rect = Some(LayerRect {
                x: clip.transform.x,
                y: clip.transform.y,
                width: tex_w,
                height: tex_h,
            });

            (tail, matte_rect)
        }

        ClipType::Adjustment => {
            if !clip.effects.is_empty() {
                let adjust_id = next_id();
                nodes.push(RenderNode::Adjustment {
                    node_id: adjust_id.clone(),
                    input: Port::new("__composite_accumulator"),
                    effects: clip.effects.iter().map(map_effect).collect(),
                    opacity,
                });
                (adjust_id, None)
            } else {
                let blank_id = next_id();
                nodes.push(RenderNode::SolidColor {
                    node_id: blank_id.clone(),
                    color: [0.0, 0.0, 0.0, 0.0],
                    width: width as f32,
                    height: height as f32,
                });
                (blank_id, None)
            }
        }

        ClipType::Shape => {
            let shape = clip.shape.as_ref();
            let color = shape.map(|s| s.fill).unwrap_or([0x80, 0x80, 0x80, 255]);
            let shape_id = next_id();
            nodes.push(RenderNode::Shape {
                node_id: shape_id.clone(),
                color: [
                    color[0] as f32 / 255.0,
                    color[1] as f32 / 255.0,
                    color[2] as f32 / 255.0,
                    color[3] as f32 / 255.0 * opacity as f32,
                ],
                border_radius_norm: shape.map(|s| s.border_radius_norm as f32).unwrap_or(0.0),
                width: width as f32,
                height: height as f32,
            });
            // Approved order (R0-B1): effects in source space, then transform,
            // mirroring the CPU shape path (full-canvas scratch → effects →
            // transformed rect). The historical bare-Shape fast path is kept
            // only for an identity transform at the origin with no effects.
            let t = &clip.transform;
            let scale_rot_identity = (t.scale_x - 1.0).abs() < 1e-6
                && (t.scale_y - 1.0).abs() < 1e-6
                && t.rotate.abs() < 1e-6
                && !t.flip_x
                && !t.flip_y;
            if scale_rot_identity && t.x == 0.0 && t.y == 0.0 && clip.effects.is_empty() {
                return (shape_id, None);
            }
            let src_w = width as f64;
            let src_h = height as f64;
            let mut tail = shape_id;
            if !clip.effects.is_empty() {
                let effects_id = next_id();
                nodes.push(RenderNode::EffectStack {
                    node_id: effects_id.clone(),
                    input: Port::new(&tail),
                    effects: clip.effects.iter().map(map_effect).collect(),
                });
                tail = effects_id;
            }
            if !scale_rot_identity {
                let pivot_x = t.anchor_x * src_w;
                let pivot_y = t.anchor_y * src_h;
                let transform_id = next_id();
                nodes.push(RenderNode::Transform {
                    node_id: transform_id.clone(),
                    input: Port::new(&tail),
                    x: pivot_x,
                    y: pivot_y,
                    scale_x: t.scale_x,
                    scale_y: t.scale_y,
                    rotate: t.rotate,
                    anchor_x: t.anchor_x,
                    anchor_y: t.anchor_y,
                    flip_x: t.flip_x,
                    flip_y: t.flip_y,
                    source_width: src_w as f32,
                    source_height: src_h as f32,
                });
                tail = transform_id;
            }
            let needs_transform = !scale_rot_identity;
            let box_w = if needs_transform { src_w * t.scale_x.abs() } else { src_w };
            let box_h = if needs_transform { src_h * t.scale_y.abs() } else { src_h };
            let rect = Some(LayerRect {
                x: t.x,
                y: t.y,
                width: (box_w.max(1.0).floor()).max(1.0),
                height: (box_h.max(1.0).floor()).max(1.0),
            });
            (tail, rect)
        }

        ClipType::Merged => {
            let entries = clip.merged_clip_data.as_deref().unwrap_or(&[]);
            if entries.is_empty() {
                let blank_id = next_id();
                nodes.push(RenderNode::SolidColor {
                    node_id: blank_id.clone(),
                    color: [0.0, 0.0, 0.0, 0.0],
                    width: width as f32,
                    height: height as f32,
                });
                return (blank_id, None);
            }
            let mut child_layers = Vec::new();
            for (idx, entry) in entries.iter().enumerate() {
                let child_opacity = entry
                    .details
                    .get("opacity")
                    .and_then(|v| v.as_f64())
                    .map(|o| (o / 100.0).clamp(0.0, 1.0))
                    .unwrap_or(1.0);
                let child_eval = ner_evaluation::types::EvaluatedClip {
                    clip_id: entry.id.clone(),
                    clip_type: entry.clip_type,
                    visible: true,
                    z_index: idx as i32,
                    transform: ner_evaluation::types::EvaluatedTransform {
                        x: entry.transform.x,
                        y: entry.transform.y,
                        scale_x: entry.transform.scale_x,
                        scale_y: entry.transform.scale_y,
                        rotate: entry.transform.rotate,
                        anchor_x: entry.transform.anchor_x,
                        anchor_y: entry.transform.anchor_y,
                        width: width as f64,
                        height: height as f64,
                        flip_x: entry.transform.flip_x,
                        flip_y: entry.transform.flip_y,
                    },
                    compositing: ner_evaluation::types::EvaluatedCompositing {
                        blend_mode: BlendMode::Normal,
                        opacity: child_opacity,
                        blend_mode_param: None,
                    },
                    effects: vec![],
                    crop: None,
                    typography: None,
                    media: entry.details.get("src").and_then(|v| v.as_str()).map(|src| {
                        ner_evaluation::types::MediaRef {
                            src: src.to_string(),
                            provider_key: src.to_string(),
                            local_time_ms: entry.trim.from,
                            width: width as f64,
                            height: height as f64,
                            frame_blend: 0.0,
                            time_interpolation: Default::default(),
                            speed_changed: false,
                            source_reversed: false,
                            trim_from_ms: entry.trim.from,
                            trim_to_ms: entry.trim.to,
                        }
                    }),
                    transition_opacity: 1.0,
                    additive_blend: false,
                    is_adjustment: false,
                    is_colormatte: entry.clip_type == ClipType::ColorMatte,
                    colormatte_color: None,
                    shape: None,
                    merged_clip_data: None,
                    track_type: clip.track_type.clone(),
                    track_order: idx as u32,
                    masks: vec![],
                    transition_kind: None,
                    transition_params: std::collections::HashMap::new(),
                    transition_pair_clip_id: None,
                    transition_progress: 0.0,
                    transition_is_incoming: false,
                };
                let (child_src, child_rect) =
                    build_clip_source(&child_eval, nodes, next_id, width, height, 1.0);
                child_layers.push(CompositeLayer {
                    input: Port::new(&child_src),
                    blend_mode: BlendMode::Normal,
                    opacity: child_opacity,
                    z_index: idx as i32,
                    dest_rect: child_rect,
                    source_has_alpha: false,
                    blend_mode_param: None,
                    order_rank: 0,
                    ..CompositeLayer::default()
                });
            }
            let group_id = format!("group_{}", next_id());
            nodes.push(RenderNode::Composite {
                node_id: group_id.clone(),
                layers: child_layers,
            });
            let after_fx = if clip.effects.is_empty() {
                group_id
            } else {
                let fx_id = next_id();
                nodes.push(RenderNode::EffectStack {
                    node_id: fx_id.clone(),
                    input: Port::new(&group_id),
                    effects: clip.effects.iter().map(map_effect).collect(),
                });
                fx_id
            };
            (after_fx, None)
        }

        ClipType::Audio
        | ClipType::MotionGraphic
        | ClipType::Illustration
        | ClipType::Overlay => {
            let blank_id = next_id();
            nodes.push(RenderNode::SolidColor {
                node_id: blank_id.clone(),
                color: [0.0, 0.0, 0.0, 0.0],
                width: width as f32,
                height: height as f32,
            });
            (blank_id, None)
        }
    }
}

/// Add a MaskNode wrapper if the clip has masks. Masks operate on the source
/// texture in place, so the clip's placement rect passes through unchanged.
fn build_mask_chain(
    input_id: &str,
    rect: Option<LayerRect>,
    clip: &ner_evaluation::types::EvaluatedClip,
    nodes: &mut Vec<RenderNode>,
    next_id: &mut impl FnMut() -> String,
) -> (String, Option<LayerRect>) {
    if !clip.masks.is_empty() {
        let mask_id = next_id();
        let mask_params: Vec<MaskParams> = clip.masks.iter().map(mask_to_params).collect();
        nodes.push(RenderNode::MaskNode {
            node_id: mask_id.clone(),
            input: Port::new(input_id),
            masks: mask_params,
        });
        (mask_id, rect)
    } else {
        (input_id.to_string(), rect)
    }
}
