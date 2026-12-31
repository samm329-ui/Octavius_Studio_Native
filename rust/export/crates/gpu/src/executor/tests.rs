//! Integration and regression tests for GPU executor.

use super::*;

#[tokio::test]
async fn texture_pool_never_reuses_other_format() {
    let Some(device) = GpuDevice::new().await.unwrap() else {
        return;
    };
    let executor = RenderGraphExecutor::new(device);
    let (fp16, _) =
        executor.create_render_target_for_format(8, 8, "fp16", TextureFormat::Rgba16Float);
    assert!(executor
        .readback_texture(&fp16, 8, 8, 0)
        .unwrap_err()
        .to_string()
        .contains("does not support"));
    let fp16 = Arc::new(fp16);
    let key = TexturePoolKey::from_texture(&fp16);
    executor
        .texture_pool
        .borrow_mut()
        .entry(key)
        .or_default()
        .push(fp16);
    let (rgba8, _) = executor.create_render_target(8, 8, "rgba8");
    assert_eq!(rgba8.format(), TextureFormat::Rgba8UnormSrgb);
    assert_eq!(executor.texture_pool.borrow().get(&key).unwrap().len(), 1);
    let (fp16_again, _) =
        executor.create_render_target_for_format(8, 8, "fp16_again", TextureFormat::Rgba16Float);
    assert_eq!(fp16_again.format(), TextureFormat::Rgba16Float);
    assert_eq!(RenderGraphExecutor::texture_bytes(&rgba8), 8 * 8 * 4);
    assert_eq!(RenderGraphExecutor::texture_bytes(&fp16_again), 8 * 8 * 8);
    assert!(executor.texture_pool.borrow().get(&key).unwrap().is_empty());
}

#[tokio::test]
async fn readback_ring_keeps_format_specific_slots() {
    let Some(device) = GpuDevice::new().await.unwrap() else {
        return;
    };
    let ring = ReadbackRing::with_capacity(4);
    let (rgba8, pitch8) =
        ring.acquire_for_format(&device.device, 40, 2, TextureFormat::Rgba8UnormSrgb);
    assert_eq!(pitch8, 256);
    ring.release_for_format(rgba8, 40, 2, pitch8, TextureFormat::Rgba8UnormSrgb);
    assert_eq!(ring.free_bytes(), 512);
    let (fp16, pitch16) =
        ring.acquire_for_format(&device.device, 40, 2, TextureFormat::Rgba16Float);
    assert_eq!(pitch16, 512);
    assert_eq!(ring.free_slots(), 1, "FP16 must not consume an RGBA8 slot");
    ring.release_for_format(fp16, 40, 2, pitch16, TextureFormat::Rgba16Float);
    assert_eq!(ring.free_bytes(), 1536);
    let (invalid, pitch) =
        ring.acquire_for_format(&device.device, 40, 2, TextureFormat::Rgba8UnormSrgb);
    let parked = ring.free_slots();
    // Reused the parked 512-byte RGBA8 slot: 1024 FP16 parked + 512 RGBA8 in flight.
    assert_eq!(ring.free_bytes(), 1024);
    assert_eq!(ring.in_flight_bytes(), 512);
    assert_eq!(ring.accounting_bytes(), 1024 + 512);
    ring.release_for_format(invalid, 40, 2, pitch * 2, TextureFormat::Rgba8UnormSrgb);
    assert_eq!(
        ring.free_slots(),
        parked,
        "invalid row pitch must not enter the pool"
    );
    assert_eq!(ring.in_flight_bytes(), 0);
    assert_eq!(ring.accounting_bytes(), 1024);
}

#[tokio::test]
async fn readback_lease_accounts_in_flight_and_never_parks_mapped_buffers() {
    let Some(device) = GpuDevice::new().await.unwrap() else {
        return;
    };
    let ring = ReadbackRing::with_capacity(2);
    assert_eq!(ring.free_bytes(), 0);
    assert_eq!(ring.in_flight_bytes(), 0);
    assert_eq!(ring.accounting_bytes(), 0);

    // Acquire and cleanly release (unmapped) -> parks slot and returns in_flight to 0.
    {
        let mut lease = ring.acquire_leased(&device.device, 40, 2);
        assert_eq!(ring.free_bytes(), 0);
        assert_eq!(ring.in_flight_bytes(), 512);
        assert_eq!(ring.accounting_bytes(), 512);
        lease.mark_mapped();
        lease.mark_unmapped();
    }
    assert_eq!(ring.free_slots(), 1);
    assert_eq!(ring.free_bytes(), 512);
    assert_eq!(ring.in_flight_bytes(), 0);
    assert_eq!(ring.accounting_bytes(), 512);

    // Reuse parked slot -> moves 512 from parked to in_flight; drop while mapped
    // (simulating timeout / channel disconnect / cancel) -> DROPS buffer, never parks.
    {
        let mut lease = ring.acquire_leased(&device.device, 40, 2);
        assert_eq!(ring.free_slots(), 0);
        assert_eq!(ring.in_flight_bytes(), 512);
        assert_eq!(ring.accounting_bytes(), 512);
        lease.mark_mapped();
    }
    assert_eq!(ring.free_slots(), 0, "mapped buffer must never return to pool");
    assert_eq!(ring.free_bytes(), 0);
    assert_eq!(ring.in_flight_bytes(), 0);
    assert_eq!(ring.accounting_bytes(), 0);

    // Clearing parked slots while another lease is in flight keeps in_flight accounted.
    let parked_lease = ring.acquire_leased(&device.device, 40, 2);
    parked_lease.release();
    let active_lease = ring.acquire_leased(&device.device, 40, 2);
    let extra_lease = ring.acquire_leased(&device.device, 40, 2);
    assert_eq!(ring.in_flight_bytes(), 1024);
    ring.clear();
    assert_eq!(ring.free_slots(), 0);
    assert_eq!(ring.accounting_bytes(), 1024);
    drop(active_lease);
    drop(extra_lease);
    assert_eq!(ring.in_flight_bytes(), 0);
    assert_eq!(ring.accounting_bytes(), ring.free_bytes() as u64);

    // Capacity rejection still releases in_flight and keeps accounting exact.
    let cap_ring = ReadbackRing::with_capacity(0);
    {
        let _lease = cap_ring.acquire_leased(&device.device, 40, 2);
        assert_eq!(cap_ring.in_flight_bytes(), 512);
        assert_eq!(cap_ring.accounting_bytes(), 512);
    }
    assert_eq!(cap_ring.free_slots(), 0);
    assert_eq!(cap_ring.in_flight_bytes(), 0);
    assert_eq!(cap_ring.accounting_bytes(), 0);
}

#[tokio::test]
async fn readback_texture_cancellation_drops_mapped_buffer_and_reconciles_accounting() {
    let Some(device) = GpuDevice::new().await.unwrap() else {
        return;
    };
    let mut exec = RenderGraphExecutor::new(device);
    let token = tokio_util::sync::CancellationToken::new();
    token.cancel();
    exec.cancellation = Some(token);
    let (tex, _view) = exec.create_render_target_for_format(
        16,
        16,
        "cancel_target",
        TextureFormat::Rgba8UnormSrgb,
    );
    let err = exec.readback_texture(&tex, 16, 16, 0).unwrap_err();
    assert!(
        format!("{err:#}").contains("cancelled"),
        "expected cancellation error, got {err:#}"
    );
    assert_eq!(exec.readback_ring.free_slots(), 0, "mapped buffer must not park");
    assert_eq!(exec.readback_ring.in_flight_bytes(), 0);
    assert_eq!(exec.readback_ring.accounting_bytes(), 0);
}

#[cfg(test)]
mod transform_regression_tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Arc;

    /// Regression test for the "GPU transform erases the text texture" report.
    /// Renders a known-nonzero (solid opaque) source texture through
    /// `render_transform` at scale 1.0 and 0.85 and asserts the OUTPUT contains
    /// at least one non-transparent pixel. This isolates the Transform stage
    /// from the text rasterizer / composite: if this passes, the transform is
    /// not the cause of a missing text layer (the real cause is elsewhere).
    #[tokio::test]
    async fn transform_preserves_nonzero_source_at_scale_1_and_0_85() {
        let dev = match GpuDevice::new().await.expect("GpuDevice::new panicked") {
            Some(d) => d,
            None => {
                eprintln!("SKIP transform_regression_tests: no GPU adapter available");
                return;
            }
        };
        let mut exec = RenderGraphExecutor::new(dev);

        // Known nonzero source: fully opaque red.
        let (sw, sh) = (64u32, 32u32);
        let mut rgba = vec![0u8; (sw * sh * 4) as usize];
        for p in rgba.chunks_mut(4) {
            p[0] = 255;
            p[1] = 0;
            p[2] = 0;
            p[3] = 255;
        }
        let tex = Arc::new(exec.create_render_target(sw, sh, "src").0);
        exec.write_texture_aligned(&tex, &rgba, sw, sh, "src");

        let node_id = "src".to_string();
        let mut prev: HashMap<String, Arc<wgpu::Texture>> = HashMap::new();
        prev.insert(node_id.clone(), tex);

        for &scale in &[1.0_f64, 0.85_f64] {
            let out = exec
                .render_transform(
                    "t",
                    &Port::new(&node_id),
                    0.5 * sw as f64,
                    0.5 * sh as f64,
                    scale,
                    scale,
                    0.0,
                    0.5,
                    0.5,
                    false,
                    false,
                    sw as f32,
                    sh as f32,
                    &prev,
                    0,
                )
                .expect("render_transform failed");
            let (ow, oh) = (out.size().width, out.size().height);
            let pixels = exec
                .readback_texture(&out, ow, oh, 0)
                .expect("readback failed");
            let nonzero = pixels.chunks(4).any(|p| p[3] > 0);
            assert!(
                nonzero,
                "Transform at scale {} produced an entirely empty (all-zero) output texture",
                scale
            );
        }
    }

    /// F-02 parity anchor: the GPU `fs_transform` sampling map must place
    /// the four quadrants of this asymmetric 12x6 source exactly where the
    /// CPU `composite_block_transform` contract (renderer crate,
    /// `f02_rotate_plus90_quadrants_clockwise` /
    /// `f02_rotate_minus90_quadrants_counterclockwise`) places them:
    ///   +90 (clockwise, y-down): NW=blue  NE=red    SE=green  SW=yellow
    ///   -90:                     NW=green NE=yellow SE=blue   SW=red
    /// Sample points are quadrant interiors, so bilinear/sRGB round-trip
    /// tolerance is +/-2 LSB per channel. If no GPU adapter is available
    /// this test SKIP-prints and passes vacuously (existing convention);
    /// a passing run must therefore be read together with the absence of
    /// the SKIP line in the test output.
    #[tokio::test]
    async fn f02_gpu_transform_quadrants_match_cpu_contract() {
        let dev = match GpuDevice::new().await.expect("GpuDevice::new panicked") {
            Some(d) => d,
            None => {
                eprintln!(
                    "SKIP f02_gpu_transform_quadrants_match_cpu_contract: no GPU adapter available"
                );
                return;
            }
        };
        let mut exec = RenderGraphExecutor::new(dev);
        let (sw, sh) = (12u32, 6u32);
        let mut rgba = vec![0u8; (sw * sh * 4) as usize];
        for y in 0..sh {
            for x in 0..sw {
                let c: [u8; 4] = match (x < 6, y < 3) {
                    (true, true) => [255, 0, 0, 255],
                    (false, true) => [0, 255, 0, 255],
                    (true, false) => [0, 0, 255, 255],
                    (false, false) => [255, 255, 0, 255],
                };
                let i = ((y * sw + x) * 4) as usize;
                rgba[i..i + 4].copy_from_slice(&c);
            }
        }
        let tex = Arc::new(exec.create_render_target(sw, sh, "src").0);
        exec.write_texture_aligned(&tex, &rgba, sw, sh, "src");
        let mut prev: HashMap<String, Arc<wgpu::Texture>> = HashMap::new();
        prev.insert("src".to_string(), tex);

        // (rotate_deg, NW, NE, SE, SW)
        let cases: [(f64, [u8; 4], [u8; 4], [u8; 4], [u8; 4]); 2] = [
            (
                90.0,
                [0, 0, 255, 255],
                [255, 0, 0, 255],
                [0, 255, 0, 255],
                [255, 255, 0, 255],
            ),
            (
                -90.0,
                [0, 255, 0, 255],
                [255, 255, 0, 255],
                [0, 0, 255, 255],
                [255, 0, 0, 255],
            ),
        ];
        for (rotate, nw, ne, se, swc) in cases {
            let out = exec
                .render_transform(
                    "t",
                    &Port::new("src"),
                    // Builder-resolved AABB-local pivot (-min of the forward
                    // AABB, render-graph builder.rs:549-557): for this
                    // symmetric 12x6 box at +/-90deg, min=(-3,-6), so the
                    // pivot in the 6x12 output texture is (3,6) — NOT
                    // anchor*source (6,3), which is only correct unrotated.
                    3.0,
                    6.0,
                    1.0,
                    1.0,
                    rotate,
                    0.5,
                    0.5,
                    false,
                    false,
                    sw as f32,
                    sh as f32,
                    &prev,
                    0,
                )
                .expect("render_transform failed");
            let (ow, oh) = (out.size().width, out.size().height);
            assert_eq!(
                (ow, oh),
                (6, 12),
                "rotated AABB must be 6x12, got {ow}x{oh}"
            );
            let pixels = exec
                .readback_texture(&out, ow, oh, 0)
                .expect("readback failed");
            let px = |x: u32, y: u32| -> [u8; 4] {
                let i = ((y * ow + x) * 4) as usize;
                [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
            };
            let near = |got: [u8; 4], want: [u8; 4]| {
                got.iter()
                    .zip(want.iter())
                    .all(|(g, w)| (*g as i16 - *w as i16).abs() <= 2)
            };
            assert!(
                near(px(1, 2), nw),
                "rotate {rotate} NW: got {:?} want {:?}",
                px(1, 2),
                nw
            );
            assert!(
                near(px(4, 2), ne),
                "rotate {rotate} NE: got {:?} want {:?}",
                px(4, 2),
                ne
            );
            assert!(
                near(px(4, 9), se),
                "rotate {rotate} SE: got {:?} want {:?}",
                px(4, 9),
                se
            );
            assert!(
                near(px(1, 9), swc),
                "rotate {rotate} SW: got {:?} want {:?}",
                px(1, 9),
                swc
            );
        }
    }
}

#[cfg(test)]
mod effect_stack_regression_tests {
    use super::*;
    use ner_evaluation::types::{EffectParams, PipelineStage};
    use ner_render_graph::types::EffectOp;
    use std::collections::HashMap;
    use std::sync::Arc;

    /// Every dispatched effect must leave an opaque source visible. The
    /// full-catalog GPU export exposed kinds that turned a red source black.
    #[tokio::test]
    async fn gpu_effects_keep_an_opaque_source_visible() {
        let dev = match GpuDevice::new().await.expect("GpuDevice::new panicked") {
            Some(d) => d,
            None => {
                eprintln!("SKIP effect_stack_regression_tests: no GPU adapter available");
                return;
            }
        };
        let mut exec = RenderGraphExecutor::new(dev);
        let (sw, sh) = (64u32, 32u32);
        let mut rgba = vec![0u8; (sw * sh * 4) as usize];
        for p in rgba.chunks_mut(4) {
            p[0] = 255;
            p[3] = 255;
        }
        let tex = Arc::new(exec.create_render_target(sw, sh, "src").0);
        exec.write_texture_aligned(&tex, &rgba, sw, sh, "src");

        // Move with realistic mid-animation progress and pixel offsets:
        // the old shader treated a 100px offset as 100 UV units -> black.
        let mut move_params = EffectParams::default();
        move_params.move_from_x = -100.0;
        move_params.move_to_x = 0.0;
        move_params.move_progress = 0.5; // F-08-Alias: plain "edge-glow" is pinned CPU-only now (donor kernel,
                                         // no generic-shader equivalent); its fi-* sibling below still runs here.
        for &kind in &["posterize", "move", "gaussian-blur", "ocx-fx-halo-edge"] {
            let op = EffectOp {
                effect_id: format!("test_{kind}"),
                kind: kind.to_string(),
                params: if kind == "move" {
                    move_params
                } else {
                    EffectParams::default()
                },
                pipeline_stage: PipelineStage::PreCrop,
                masks: Vec::new(),
            };
            let mut prev: HashMap<String, Arc<wgpu::Texture>> = HashMap::new();
            prev.insert("src".to_string(), Arc::clone(&tex));
            let out = exec
                .render_effect_stack("fx", &Port::new("src"), &[op], &prev)
                .unwrap_or_else(|e| panic!("{kind} render failed: {e:?}"));
            let pixels = exec
                .readback_texture(&out, sw, sh, 0)
                .expect("readback failed");
            assert!(
                pixels.chunks(4).any(|p| p[0] > 0 && p[3] > 0),
                "{kind} produced an entirely black/empty output"
            );
        }
    }
}

// â”€â”€â”€ Parity probe (verification only) â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
//
// Renders a single transition kind at an explicit `progress` against two solid
// source textures (red = outgoing, blue = incoming) and returns the raw RGBA8
// readback. This lets the transition-parity harness compare the native WGSL
// implementation byte-for-byte against the Preview (WebGL TransitionEngine)
// output at the *same* `progress` â€” the only meaningful parity check.

#[cfg(test)]
mod transition_parity_probe_tests {
    use super::*;
    use std::collections::HashMap;
    use std::path::PathBuf;

    const W: u32 = 64;
    const H: u32 = 64;

    fn out_dir() -> PathBuf {
        let d = std::env::var("TRANSITION_PARITY_DIR")
            .unwrap_or_else(|_| "D:/caption-tool-master/verify/frames".to_string());
        let p = PathBuf::from(d);
        std::fs::create_dir_all(&p).ok();
        p
    }

    /// Dump native (WGSL) transition frames for a curated set of kinds at fixed
    /// progress values, so they can be diffed against the Preview (WebGL)
    /// `TransitionEngine` output produced by `verify/capture-preview.mjs`.
    /// Frames written as `<dir>/native_<kind>_<p>.rgba`.
    #[tokio::test]
    async fn dump_native_parity_frames() {
        let dev = match GpuDevice::new().await.expect("GpuDevice::new panicked") {
            Some(d) => d,
            None => {
                eprintln!("SKIP dump_native_parity_frames: no GPU adapter available");
                return;
            }
        };
        let mut exec = RenderGraphExecutor::new(dev);

        // Driven by the authoritative native supported-set (single source of
        // truth for what Rust can render). Native kind names only; kind list is
        // no longer hand-maintained here.
        let kinds = ner_evaluation::types::SUPPORTED_TRANSITION_KINDS;
        let progress = [0.0_f64, 0.25, 0.5, 0.75, 1.0];
        let out = out_dir();
        let params = HashMap::new();

        for &kind in kinds {
            for &p in &progress {
                match exec.render_transition_probe(kind, p, &params, W, H) {
                    Ok(rgba) => {
                        let path = out.join(format!("native_{}_{}.rgba", kind, (p * 100.0) as u32));
                        std::fs::write(&path, &rgba).ok();
                        println!(
                            "[PARITY-NATIVE] wrote {} ({} bytes)",
                            path.display(),
                            rgba.len()
                        );
                    }
                    Err(e) => eprintln!("[PARITY-NATIVE] {}@{} FAILED: {:?}", kind, p, e),
                }
            }
        }
    }
}

#[cfg(test)]
mod effect_shader_validation_tests {
    use super::*;
    use ner_evaluation::types::{EffectParams, PipelineStage};
    use ner_render_graph::types::EffectOp;

    use super::effects::coverage::{ALIAS_KINDS, FAMILY_KINDS};
    use super::effects::shader::LEGACY_SHADER_KINDS;

    /// Every kind the GPU executor advertises: the original 52, the 16
    /// aliases and the 54 family shaders. Derived from the same constants the
    /// dispatcher uses, so a new arm cannot skip naga parsing.
    fn all_effect_kinds() -> Vec<&'static str> {
        let mut kinds = LEGACY_SHADER_KINDS.to_vec();
        kinds.extend_from_slice(ALIAS_KINDS);
        kinds.extend_from_slice(FAMILY_KINDS);
        kinds
    }

    fn op(kind: &str) -> EffectOp {
        EffectOp {
            effect_id: format!("test_{}", kind),
            kind: kind.to_string(),
            params: EffectParams::default(),
            pipeline_stage: PipelineStage::PreCrop,
            masks: Vec::new(),
        }
    }

    #[test]
    fn every_effect_kind_generates_valid_wgsl() {
        let mut failures = Vec::new();
        for &kind in &all_effect_kinds() {
            let source = match RenderGraphExecutor::effect_fragment_shader(&op(kind)) {
                Ok(s) => s,
                Err(e) => {
                    failures.push(format!("{}: generation failed: {:?}", kind, e));
                    continue;
                }
            };
            let module = match naga::front::wgsl::parse_str(&source) {
                Ok(m) => m,
                Err(e) => {
                    failures.push(format!(
                        "{}: parse error: {}",
                        kind,
                        e.emit_to_string(&source)
                    ));
                    continue;
                }
            };
            let mut validator = naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::default(),
            );
            if let Err(e) = validator.validate(&module) {
                failures.push(format!(
                    "{}: validation error: {}",
                    kind,
                    e.emit_to_string(&source)
                ));
            }
        }
        assert!(
            failures.is_empty(),
            "invalid effect shaders:\n{}",
            failures.join("\n")
        );
    }

    #[test]
    fn unknown_effect_kind_is_rejected_not_silently_rendered() {
        let err = RenderGraphExecutor::effect_fragment_shader(&op("no-such-effect"));
        assert!(err.is_err(), "unknown kind must bail");
    }
}

#[tokio::test]
async fn batched_execute_submits_once_for_multi_pass_graph() {
    let Some(device) = GpuDevice::new().await.unwrap() else {
        return;
    };
    let mut executor = RenderGraphExecutor::new(device);
    let transform = |node_id: &str, input: &str| RenderNode::Transform {
        node_id: node_id.into(),
        input: Port::new(input),
        x: 0.0,
        y: 0.0,
        scale_x: 1.0,
        scale_y: 1.0,
        rotate: 0.0,
        anchor_x: 0.0,
        anchor_y: 0.0,
        flip_x: false,
        flip_y: false,
        source_width: 8.0,
        source_height: 8.0,
    };
    let graph = RenderGraph {
        nodes: vec![
            RenderNode::SolidColor {
                node_id: "solid".into(),
                color: [1.0, 0.0, 0.0, 1.0],
                width: 8.0,
                height: 8.0,
            },
            transform("t1", "solid"),
            transform("t2", "t1"),
            RenderNode::Output {
                node_id: "output".into(),
                input: Port::new("t2"),
            },
        ],
        output_node: "output".into(),
        frame_width: 8,
        frame_height: 8,
        background_color: [0.0, 0.0, 0.0, 1.0],
        working_format: WorkingFormat::Rgba8Srgb,
        alpha_mode: AlphaMode::Straight,
        color_space: ColorSpace::Srgb,
    };
    let providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    let before = executor.submission_count();
    let (out, _) = executor
        .execute_to_textures(&graph, &providers, 1, 0)
        .expect("batched execute");
    assert_eq!(
        executor.submission_count() - before,
        1,
        "two transform passes must batch into ONE submission"
    );
    // Pixel sanity: identity transforms preserve the solid red.
    let pixels = executor.readback_texture(&out, 8, 8, 0).expect("readback");
    assert!(
        pixels[0] > 200 && pixels[1] < 60 && pixels[2] < 60,
        "expected red, got {:?}",
        &pixels[..4]
    );
    let before = executor.submission_count();
    let _ = executor
        .execute_to_textures(&graph, &providers, 2, 0)
        .expect("second execute");
    assert_eq!(
        executor.submission_count() - before,
        1,
        "steady-state execute also submits exactly once"
    );
}

#[tokio::test]
async fn uniform_ring_aligns_wraps_and_falls_back_for_oversize() {
    let Some(device) = GpuDevice::new().await.unwrap() else {
        return;
    };
    let executor = RenderGraphExecutor::new(device);
    let mut offsets = Vec::new();
    for _ in 0..600 {
        let (_buf, offset, size) = executor.next_uniform_slot(64);
        assert_eq!(size.get(), 64);
        assert_eq!(offset % 256, 0, "slot offsets stay device-aligned");
        offsets.push(offset);
        if offset == 0 && offsets.len() > 1 {
            break;
        }
    }
    assert!(
        offsets.len() > 2,
        "ring must hand out multiple slots before wrapping"
    );
    assert_eq!(*offsets.last().unwrap(), 0, "ring wraps to slot zero");
    assert!(
        offsets[..offsets.len() - 1].windows(2).all(|w| w[1] > w[0]),
        "offsets ascend within a lap"
    );
    let (big_buf, big_offset, big_size) = executor.next_uniform_slot(8192);
    assert_eq!(big_offset, 0);
    assert_eq!(big_size.get(), 8192);
    assert_eq!(
        big_buf.size(),
        8192,
        "oversize gets a dedicated exact buffer"
    );
}

#[tokio::test]
async fn pool_recycle_refuses_shared_texture_and_admits_sole_owned() {
    let Some(device) = GpuDevice::new().await.unwrap() else {
        return;
    };
    let executor = RenderGraphExecutor::new(device);
    let (tex, _) = executor.create_render_target(8, 8, "recycle_probe");
    let tex = Arc::new(tex);
    let shared = Arc::clone(&tex);
    executor.recycle_texture_if_unused(shared);
    assert!(
        executor
            .texture_pool
            .borrow()
            .values()
            .all(|b| b.is_empty()),
        "a texture still owned elsewhere must not enter the pool"
    );
    executor.recycle_texture_if_unused(tex);
    let key = TexturePoolKey {
        width: 8,
        height: 8,
        format: TextureFormat::Rgba8UnormSrgb,
        usage: RENDER_TARGET_USAGE,
    };
    assert_eq!(
        executor.texture_pool.borrow().get(&key).map(|b| b.len()),
        Some(1),
        "sole-owned texture is pooled under its identity key"
    );
}

// ── Phase 5.1: uniform-ring same-batch wraparound proof + batch semantics ──

fn srgb_encode(linear: f32) -> f32 {
    if linear <= 0.003_130_8 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

fn dissolve_pair(executor: &mut RenderGraphExecutor) -> Arc<PipelinePair> {
    if executor.dissolve_pipeline.is_none() {
        executor.create_dissolve_pipeline(false).unwrap();
    }
    Arc::clone(executor.dissolve_pipeline.as_ref().unwrap())
}

fn solid_texture(
    executor: &RenderGraphExecutor,
    rgba: [u8; 4],
    label: &str,
) -> (Arc<wgpu::Texture>, wgpu::TextureView) {
    let (tex, view) = executor.create_render_target(4, 4, label);
    let pixels: Vec<u8> = rgba.repeat(16);
    executor.write_texture_aligned(&tex, &pixels, 4, 4, label);
    (Arc::new(tex), view)
}

/// Record ONE dissolve draw (black→white by `progress`) into `target`.
/// The uniform comes from the ring, exactly like production transitions.
fn record_dissolve_into(
    executor: &RenderGraphExecutor,
    pair: &PipelinePair,
    view_a: &wgpu::TextureView,
    view_b: &wgpu::TextureView,
    target: &wgpu::Texture,
    target_view: &wgpu::TextureView,
    progress: f32,
) {
    let _ = target;
    let (uniform_buf, uniform_offset, uniform_size) = executor.next_uniform_slot(4);
    executor
        .device
        .queue
        .write_buffer(&uniform_buf, uniform_offset, &progress.to_le_bytes());
    let bind_group = executor
        .device
        .device
        .create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("wrap_bg"),
            layout: &pair.1,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view_a),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(view_b),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&executor.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &uniform_buf,
                        offset: uniform_offset,
                        size: Some(uniform_size),
                    }),
                },
            ],
        });
    executor.run_fullscreen_pass(&pair.0, target_view, &bind_group, 4, 4);
}

fn fresh_target(executor: &RenderGraphExecutor) -> (Arc<wgpu::Texture>, wgpu::TextureView) {
    let (tex, view) = executor.create_render_target(4, 4, "wrap_target");
    (Arc::new(tex), view)
}

#[tokio::test]
async fn uniform_wrap_within_one_batch_preserves_earlier_draws() {
    let Some(device) = GpuDevice::new().await.unwrap() else {
        return;
    };
    let mut executor = RenderGraphExecutor::new(device);
    let pair = dissolve_pair(&mut executor);
    let (_ta, view_a) = solid_texture(&executor, [0, 0, 0, 255], "wrap_black");
    let (_tb, view_b) = solid_texture(&executor, [255, 255, 255, 255], "wrap_white");
    let kept_indices = [0u32, 1, 127, 128, 255, 256, 299];
    let mut kept: Vec<(u32, Arc<wgpu::Texture>)> = Vec::new();
    let before = executor.submission_count();
    let guard = SubmissionBatchGuard::begin(&executor);
    for i in 0..300u32 {
        let (target, target_view) = fresh_target(&executor);
        record_dissolve_into(
            &executor,
            &pair,
            &view_a,
            &view_b,
            &target,
            &target_view,
            i as f32 / 299.0,
        );
        if kept_indices.contains(&i) {
            kept.push((i, target));
        }
    }
    guard.commit();
    let delta = executor.submission_count() - before;
    assert!(
        (1..=2).contains(&delta),
        "300 draws over 256 ring slots must take 1-2 submissions, got {delta}"
    );
    for (i, tex) in &kept {
        let px = executor.readback_texture(tex, 4, 4, 0).unwrap();
        let expected = (255.0 * srgb_encode(*i as f32 / 299.0)).round();
        assert!(
            (px[0] as f32 - expected).abs() <= 3.0,
            "draw {i}: channel {} != expected {expected} — same-batch uniform slot reuse \
             corrupted an earlier draw",
            px[0]
        );
        assert_eq!(px[0], px[1], "draw {i} must stay neutral gray");
        assert_eq!(px[1], px[2], "draw {i} must stay neutral gray");
    }
}

#[tokio::test]
async fn uniform_oversize_dedicated_buffer_lives_through_execution() {
    let Some(device) = GpuDevice::new().await.unwrap() else {
        return;
    };
    let mut executor = RenderGraphExecutor::new(device);
    let pair = dissolve_pair(&mut executor);
    let (_ta, view_a) = solid_texture(&executor, [0, 0, 0, 255], "over_black");
    let (_tb, view_b) = solid_texture(&executor, [255, 255, 255, 255], "over_white");
    let (target, target_view) = fresh_target(&executor);
    let guard = SubmissionBatchGuard::begin(&executor);
    let (over_buf, off, size) = executor.next_uniform_slot(8192);
    assert_eq!(off, 0);
    assert_eq!(size.get(), 8192);
    assert_eq!(over_buf.size(), 8192);
    let mut data = vec![0u8; 8192];
    data[..4].copy_from_slice(&1.0f32.to_le_bytes());
    executor.device.queue.write_buffer(&over_buf, 0, &data);
    let bind_group = executor
        .device
        .device
        .create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("oversize_bg"),
            layout: &pair.1,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view_a),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view_b),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&executor.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &over_buf,
                        offset: 0,
                        size: Some(size),
                    }),
                },
            ],
        });
    // Drop our Arc BEFORE execution: the bind group must keep the
    // dedicated buffer alive through the submitted draw.
    drop(over_buf);
    executor.run_fullscreen_pass(&pair.0, &target_view, &bind_group, 4, 4);
    drop(bind_group);
    guard.commit();
    let px = executor.readback_texture(&target, 4, 4, 0).unwrap();
    assert!(
        px[0] > 250,
        "progress=1.0 must render white, got {:?}",
        &px[..4]
    );
}

#[tokio::test]
async fn discarded_batch_never_exposes_partial_frame_and_standalone_submits() {
    let Some(device) = GpuDevice::new().await.unwrap() else {
        return;
    };
    let mut executor = RenderGraphExecutor::new(device);
    let pair = dissolve_pair(&mut executor);
    let (_ta, view_a) = solid_texture(&executor, [0, 0, 0, 255], "disc_black");
    let (_tb, view_b) = solid_texture(&executor, [255, 255, 255, 255], "disc_white");
    let (target, target_view) = fresh_target(&executor);

    // Standalone (no batch): submits immediately, exactly once per draw.
    let before = executor.submission_count();
    record_dissolve_into(
        &executor,
        &pair,
        &view_a,
        &view_b,
        &target,
        &target_view,
        1.0,
    );
    assert_eq!(
        executor.submission_count() - before,
        1,
        "standalone submits at once"
    );
    let px = executor.readback_texture(&target, 4, 4, 0).unwrap();
    assert!(
        px[0] > 250,
        "standalone white draw must be visible, got {:?}",
        &px[..4]
    );

    // Discarded batch: recorded black draw must never become visible.
    let before = executor.submission_count();
    {
        let guard = SubmissionBatchGuard::begin(&executor);
        record_dissolve_into(
            &executor,
            &pair,
            &view_a,
            &view_b,
            &target,
            &target_view,
            0.0,
        );
        drop(guard);
    }
    assert_eq!(
        executor.submission_count() - before,
        0,
        "discarded batch must submit nothing"
    );
    let px = executor.readback_texture(&target, 4, 4, 0).unwrap();
    assert!(
        px[0] > 250,
        "discarded draw must not overwrite, got {:?}",
        &px[..4]
    );
}

#[tokio::test]
async fn readback_during_batch_flushes_and_observes_frame() {
    let Some(device) = GpuDevice::new().await.unwrap() else {
        return;
    };
    let mut executor = RenderGraphExecutor::new(device);
    let pair = dissolve_pair(&mut executor);
    let (_ta, view_a) = solid_texture(&executor, [0, 0, 0, 255], "rb_black");
    let (_tb, view_b) = solid_texture(&executor, [255, 255, 255, 255], "rb_white");
    let (target, target_view) = fresh_target(&executor);
    let before = executor.submission_count();
    let guard = SubmissionBatchGuard::begin(&executor);
    record_dissolve_into(
        &executor,
        &pair,
        &view_a,
        &view_b,
        &target,
        &target_view,
        1.0,
    );
    let px = executor.readback_texture(&target, 4, 4, 0).unwrap();
    assert!(
        px[0] > 250,
        "readback mid-batch must observe the flushed frame, got {:?}",
        &px[..4]
    );
    // Flush submit + readback's own copy submit = 2; commit adds none.
    assert_eq!(
        executor.submission_count() - before,
        2,
        "flush + readback copy are the two submissions"
    );
    guard.commit();
    assert_eq!(
        executor.submission_count() - before,
        2,
        "commit after flush submits nothing more"
    );
}

#[test]
fn pool_budget_shrinks_under_pressure() {
    use ner_protocol::resource_pressure::ResourcePressureTier;
    assert_eq!(
        pool_max_bytes(ResourcePressureTier::Normal, false),
        MAX_POOL_BYTES
    );
    assert_eq!(
        pool_max_bytes(ResourcePressureTier::Elevated, false),
        MAX_POOL_BYTES / 2
    );
    assert_eq!(pool_max_bytes(ResourcePressureTier::Critical, false), 0);
    // Integrated GPUs share system memory: halved again at every tier.
    assert_eq!(
        pool_max_bytes(ResourcePressureTier::Normal, true),
        MAX_POOL_BYTES / 2
    );
    assert_eq!(
        pool_max_bytes(ResourcePressureTier::Elevated, true),
        MAX_POOL_BYTES / 4
    );
    assert_eq!(pool_max_bytes(ResourcePressureTier::Critical, true), 0);
}

#[tokio::test]
async fn pool_repeated_recycle_stays_bounded() {
    let Some(device) = GpuDevice::new().await.unwrap() else {
        return;
    };
    let executor = RenderGraphExecutor::new(device);
    let texes: Vec<Arc<wgpu::Texture>> = (0..6)
        .map(|_| Arc::new(executor.create_render_target(8, 8, "bound_probe").0))
        .collect();
    for tex in texes {
        executor.recycle_texture_if_unused(tex);
    }
    let key = TexturePoolKey {
        width: 8,
        height: 8,
        format: TextureFormat::Rgba8UnormSrgb,
        usage: RENDER_TARGET_USAGE,
    };
    assert_eq!(
        executor.texture_pool.borrow().get(&key).map(|b| b.len()),
        Some(MAX_POOL_PER_SIZE),
        "pool admits at most MAX_POOL_PER_SIZE per identity under repeated recycle"
    );
}

#[tokio::test]
async fn pooled_texture_waits_for_gpu_completion_before_reuse() {
    let Some(device) = GpuDevice::new().await.unwrap() else {
        eprintln!("No GPU adapter available; completion-gate test not exercised");
        return;
    };
    let executor = RenderGraphExecutor::new(device);
    let (texture, _) = executor.create_render_target(8, 8, "fence_probe");
    executor.recycle_texture_if_unused(Arc::new(texture));
    // Hold the fence closed to verify the pool cannot hand out the texture.
    let gate = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    *executor.pool_fence.borrow_mut() = Some(gate);
    let key = TexturePoolKey {
        width: 8, height: 8, format: TextureFormat::Rgba8UnormSrgb,
        usage: RENDER_TARGET_USAGE,
    };
    let _ = executor.create_render_target(8, 8, "while_in_flight");
    assert_eq!(executor.texture_pool.borrow().get(&key).map(Vec::len), Some(1));
    // Test-only wait. Production polling is nonblocking.
    *executor.pool_fence.borrow_mut() = None;
    executor.seal_pool_fence();
    executor.device.device.poll(wgpu::Maintain::Wait);
    assert!(executor.pool_reuse_ready());
    let _ = executor.create_render_target(8, 8, "after_completion");
    assert_eq!(executor.texture_pool.borrow().get(&key).map(Vec::len), Some(0));
}

#[tokio::test]
async fn packed_upload_preserves_unaligned_rows() {
    let Some(device) = GpuDevice::new().await.unwrap() else {
        eprintln!("SKIP packed upload: no GPU adapter");
        return;
    };
    let executor = RenderGraphExecutor::new(device);
    let (width, height) = (65, 3);
    let (texture, _) = executor.create_render_target(width, height, "packed_rgba8");
    let pixels: Vec<u8> = (0..width * height * 4).map(|i| (i % 251) as u8).collect();
    executor.write_texture_aligned(&texture, &pixels, width, height, "packed_rgba8");
    assert_eq!(executor.readback_texture(&texture, width, height, 0).unwrap(), pixels);

    let (texture, _) = executor.create_render_target_for_format(
        width, height, "packed_fp16", TextureFormat::Rgba16Float,
    );
    // Finite half-float bit patterns, with a different value in each row.
    let pixels: Vec<u8> = (0..width * height * 4)
        .flat_map(|i| (0x3000u16 + (i % 1024) as u16).to_le_bytes())
        .collect();
    executor.write_texture_fp16_aligned(&texture, &pixels, width, height, "packed_fp16");
    let readback = crate::canonical::readback_canonical(&executor.device, &texture).unwrap();
    assert_eq!(readback.data, pixels);
}
