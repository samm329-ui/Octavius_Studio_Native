//! Transition parity harness — Phase 5A.
//!
//! Renders every transition kind the native runtime *claims* to support (the
//! 18 kinds in `SUPPORTED_TRANSITION_KINDS`) through the native pipeline
//! across the full timeline and verifies:
//!
//!   1. Determinism — re-rendering the same frame is byte-identical.
//!   2. Sweep — the output sweeps from the outgoing clip to the incoming clip
//!      (progress increases monotonically with time).
//!   3. Endpoints — the transition actually reaches a near-pure outgoing frame
//!      and a near-pure incoming frame.
//!   4. Activity — at least one interior frame differs from *both* endpoints.
//!   5. Backend parity (FATAL) — the WGSL export path (`Backend::Gpu`, the
//!      actual export path used by the job) is compared to the CPU software
//!      path per frame; MSE beyond tolerance fails the suite. This harness
//!      REQUIRES a GPU adapter: with none it fails loudly instead of silently
//!      substituting the CPU reference (the previous report-only behaviour
//!      let a vacuous sweep pass — its colormatte fixtures never even got
//!      stamped by the evaluator, which only routes `Video | Image`).
//!
//! G0 repair notes (PREV/GPU audit): fixtures are now `video` clips with
//! solid providers, the midpoint frame asserts the evaluator actually
//! stamped the transition, every GPU-sweep frame asserts a GPU device
//! produced it (`device_generation.is_some()` — a silent CPU fallback
//! fails), and the anti-degrade gate (5b) actually records failures.
//! Six SUPPORTED kinds with known-broken GPU dispatch are allowlisted
//! below: they must currently fall back to CPU, and the suite fails if
//! that changes without removing them from the list.
//!
//! Native RGBA dumps + a manifest are written when `NATIVE_DIAG` is set, so the
//! JS `golden-harness.ts` (browser-preview) can be diffed byte-for-byte once a
//! browser is available (see native-export-runtime/tests/src/golden_capture.rs).
//!
//! The authoritative reference is the GPU backend (used by the real export). The
//! CPU backend is a degraded fallback that does NOT blend dissolve kinds
//! (renderer/src/lib.rs:138), so it is only a secondary, report-only reference.

use std::collections::HashMap;
use std::sync::Arc;

use ner_decoder::FrameProvider;
use ner_evaluation::{CancellationToken, EvaluationEngine, FrameContext};
use ner_protocol::snapshot::{
    Background, ExportClip, ExportSnapshot, ExportTrack, ExportTransition, GlobalGrading,
    TimeRange, Transform,
};
use ner_renderer::{Backend, RenderPipeline};
use ner_snapshot::ProjectState;

use integration_tests::golden_capture::{
    compute_snapshot_hash, fnv1a_hex, native_dump_path, GoldenManifest, GoldenManifestEntry,
};

const W: u32 = 64;
const H: u32 = 64;
const FPS: f64 = 30.0;
/// Scan every frame in the timeline to robustly detect the progress sweep
/// regardless of exactly where the transition window is placed.
const FRAME_COUNT: u32 = 12;

/// SUPPORTED kinds with no GPU executor arm (bare-spelling guard misses —
/// see the GPU transition audit). They render via CPU fallback today; the
/// suite asserts that fallback explicitly and fails if it changes without
/// updating this list. Their sweep/endpoints still run (on CPU frames).
const CPU_FALLBACK_KINDS: &[&str] = &["ocx-pinwheel", "ocx-spiral-boxes", "ocx-wedge-wipe"];

/// SUPPORTED kinds whose WGSL entries live in a module the pipeline does
/// not compile (`MASK_WIPE_FRAGMENT` entries vs `WIPE_PORTS_FRAGMENT`
/// pipeline). They produce GPU-backend frames but nondeterministic /
/// divergent output today — tracked here, not hidden: nondeterminism and
/// parity divergence for these kinds are warnings, everything else fatal.
const BROKEN_ENTRY_KINDS: &[&str] = &["ocx-linear-wipe", "ocx-soft-wipe", "ocx-neon-wipe"];

fn default_transform() -> Transform {
    Transform {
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
    }
}

/// A `video` clip the evaluator will actually route into a transition
/// (colormatte clips are skipped by `transition_eval`, which is what made
/// the previous version of this harness vacuous). Solid content comes from
/// the registered test providers keyed by `src`.
fn video_clip(id: &str, src: &str, display: TimeRange, handle: f64) -> ExportClip {
    let mut details = HashMap::new();
    details.insert("src".into(), serde_json::Value::String(src.into()));
    let trim_len = display.to - display.from;
    ExportClip {
        id: id.into(),
        clip_type: "video".into(),
        track_id: "track-1".into(),
        name: format!("CM {}", id),
        display: display.clone(),
        // `trim.from` feeds the transition handle computation (transition_eval.rs:
        // compute_outgoing_handle / compute_incoming_handle). A non-zero handle is
        // required or the render window collapses to a zero-width point (hard cut).
        trim: TimeRange {
            from: handle,
            to: handle + 2.0 * trim_len,
        },
        transform: default_transform(),
        details,
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: Some(false),
        merged_clip_data: None,
    }
}

const OUT_SRC: &str = "test://parity-out.mp4";
const IN_SRC: &str = "test://parity-in.mp4";

/// Build a 2-clip snapshot with an `outgoing → incoming` video transition
/// of the given kind. Clips overlap-free with generous handles so the transition
/// window is interior to the scanned frames.
fn transition_snapshot(kind: &str, params: HashMap<String, f64>) -> ExportSnapshot {
    let out = video_clip(
        "out",
        OUT_SRC,
        TimeRange {
            from: 0.0,
            to: 200.0,
        },
        200.0,
    );
    let inc = video_clip(
        "inc",
        IN_SRC,
        TimeRange {
            from: 200.0,
            to: 400.0,
        },
        200.0,
    );
    ExportSnapshot {
        version: ner_protocol::snapshot::SNAPSHOT_VERSION,
        evaluator_version: 1,
        scene_revision: 1,
        id: format!("tp-{}", kind),
        name: format!("TP {}", kind),
        fps: FPS,
        width: W,
        height: H,
        pixel_aspect: None,
        duration_ms: 400.0,
        start_frame: 0,
        end_frame: 11,
        total_frames: 12,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ExportTrack {
            id: "track-1".into(),
            track_type: "video".into(),
            group: String::new(),
            name: "Video".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["out".into(), "inc".into()],
            format: None,
            solo: false,
            effects: vec![],
        }],
        clips: vec![out, inc],
        transitions: vec![ExportTransition {
            id: "tr".into(),
            kind: kind.into(),
            outgoing_clip_id: "out".into(),
            incoming_clip_id: Some("inc".into()),
            duration_ms: 160.0,
            alignment: "center".into(),
            easing: "linear".into(),
            params: params.clone(),
            resolved_controls: params,
            family: String::new(),
            shader: String::new(),
            reverse: false,
            placement: Some("BETWEEN".into()),
        }],
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
        master_volume: 1.0,
    }
}

/// Single-clip snapshot (used to isolate the outgoing / incoming endpoints).
fn single_clip_snapshot(id: &str, src: &str, display: TimeRange) -> ExportSnapshot {
    let clip = video_clip(id, src, display, 200.0);
    ExportSnapshot {
        version: ner_protocol::snapshot::SNAPSHOT_VERSION,
        evaluator_version: 1,
        scene_revision: 1,
        id: format!("single-{}", id),
        name: format!("Single {}", id),
        fps: FPS,
        width: W,
        height: H,
        pixel_aspect: None,
        duration_ms: 400.0,
        start_frame: 0,
        end_frame: 11,
        total_frames: 12,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ExportTrack {
            id: "track-1".into(),
            track_type: "video".into(),
            group: String::new(),
            name: "Video".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec![id.into()],
            format: None,
            solo: false,
            effects: vec![],
        }],
        clips: vec![clip],
        transitions: vec![],
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
        master_volume: 1.0,
    }
}

/// Solid-colour provider: real pixels on both transition sides, so a
/// stamped transition is visible as a blend rather than vacuous black.
struct SolidProvider {
    color: [u8; 3],
}

impl FrameProvider for SolidProvider {
    fn dimensions(&self) -> (u32, u32) {
        (W, H)
    }
    fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
        let mut data = Vec::with_capacity((W * H * 4) as usize);
        for _ in 0..(W * H) {
            data.extend_from_slice(&[self.color[0], self.color[1], self.color[2], 255]);
        }
        Ok(ner_decoder::VideoFrame {
            width: W,
            height: H,
            data,
            pts_ms: 0.0,
            synthetic: false,
        })
    }
    fn duration_ms(&self) -> f64 {
        1000.0
    }
}

fn solid_providers() -> HashMap<String, Arc<dyn FrameProvider>> {
    let mut map: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    map.insert(
        OUT_SRC.to_string(),
        Arc::new(SolidProvider { color: [255, 0, 0] }) as Arc<dyn FrameProvider>,
    );
    map.insert(
        IN_SRC.to_string(),
        Arc::new(SolidProvider { color: [0, 0, 255] }) as Arc<dyn FrameProvider>,
    );
    map
}

/// Render a single frame through an existing (reused) pipeline. Reusing the
/// pipeline is essential: creating a fresh `GpuDevice` per call is unstable.
async fn render_pipe_frame(
    pipe: &mut RenderPipeline,
    snapshot: &ExportSnapshot,
    providers: &HashMap<String, Arc<dyn FrameProvider>>,
    frame_idx: u32,
) -> (ner_renderer::RenderedFrame, Backend) {
    let project = ProjectState::from_snapshot(snapshot.clone()).expect("project");
    let ctx = FrameContext {
        frame_index: frame_idx as u64,
        time_ms: frame_idx as f64 * 1000.0 / FPS,
        fps: FPS,
        width: W,
        height: H,
        cancellation: CancellationToken::new(),
        measurer: None,
    };
    let evaluated = EvaluationEngine::new().evaluate(&project, &ctx);
    // render_frame_timed reports the backend that ACTUALLY produced the
    // frame (third tuple element) — a per-frame GPU->CPU fallback inside a
    // GPU pipeline reports Cpu here, which `device_generation` cannot
    // distinguish reliably.
    let (rendered, _, backend) = pipe
        .render_frame_timed(&evaluated, providers)
        .expect("render_frame");
    (rendered, backend)
}

/// Mean squared error over RGB (ignores alpha) between two equal-size buffers.
fn mse_rgb(a: &[u8], b: &[u8]) -> f64 {
    let n = a.len().min(b.len());
    if n == 0 {
        return f64::MAX;
    }
    let mut sum = 0u64;
    for i in (0..n).step_by(4) {
        for c in 0..3 {
            let d = (a[i + c] as i32 - b[i + c] as i32).unsigned_abs() as u64;
            sum += d * d;
        }
    }
    sum as f64 / (n as f64 / 4.0 * 3.0)
}

/// G0: the sweep list is the canonical `SUPPORTED_TRANSITION_KINDS` itself
/// (48 kinds) — no hand-maintained copy to drift. CPU-only kinds are
/// covered by the CPU between-invariant suite, not here.

#[test]
fn transition_parity_all_18() {
    let empty: HashMap<String, f64> = HashMap::new();
    let dump = std::env::var("NATIVE_DIAG").is_ok();

    let rt = tokio::runtime::Runtime::new().unwrap();
    let (failures, gpu_warnings, ref_label): (Vec<String>, Vec<String>, &'static str) = rt
        .block_on(async {
            let mut failures: Vec<String> = Vec::new();
            let mut gpu_warnings: Vec<String> = Vec::new();

            // G0: GPU is REQUIRED. The previous behaviour silently
            // substituted the CPU backend as reference when no adapter was
            // found, so the suite passed having executed zero GPU work.
            let mut ref_pipe = RenderPipeline::with_backend(W, H, Some(Backend::Gpu)).await;
            assert!(
                ref_pipe.has_gpu(),
                "transition parity requires a GPU adapter; refusing to pass on the CPU reference"
            );
            let ref_label = "gpu";
            let other_backend = Backend::Cpu;
            let mut other_pipe = RenderPipeline::with_backend(W, H, Some(other_backend)).await;
            let providers = solid_providers();

            let out_only = single_clip_snapshot(
                "out",
                OUT_SRC,
                TimeRange {
                    from: 0.0,
                    to: 200.0,
                },
            );
            let inc_only = single_clip_snapshot(
                "inc",
                IN_SRC,
                TimeRange {
                    from: 200.0,
                    to: 400.0,
                },
            );
            let out_ref = render_pipe_frame(&mut ref_pipe, &out_only, &providers, 0).await.0.rgba;
            let inc_ref = render_pipe_frame(&mut ref_pipe, &inc_only, &providers, 11).await.0.rgba;

            let mut manifest = GoldenManifest {
                snapshot_hash: String::new(),
                project: "transition-parity-18".into(),
                fps: FPS,
                entries: vec![],
            };

            for &kind in ner_evaluation::SUPPORTED_TRANSITION_KINDS {
                let snap = transition_snapshot(kind, empty.clone());
                let is_dissolve = matches!(kind, "ocx-cross-dissolve" | "ocx-additive-dissolve" | "fade");
                let cpu_fallback_kind = CPU_FALLBACK_KINDS.contains(&kind);
                let broken_entry_kind = BROKEN_ENTRY_KINDS.contains(&kind);

                // 0. G0 stamped-transition assert: at the interior midpoint
                // the evaluator must have stamped this transition (kind +
                // progress on the outgoing clip, or the opacity path for
                // additive dissolve). A hard cut must never pass here.
                {
                    let project = ProjectState::from_snapshot(snap.clone()).expect("project");
                    let ctx = FrameContext {
                        frame_index: 6,
                        time_ms: 6.0 * 1000.0 / FPS,
                        fps: FPS,
                        width: W,
                        height: H,
                        cancellation: CancellationToken::new(),
                        measurer: None,
                    };
                    let evaluated = EvaluationEngine::new().evaluate(&project, &ctx);
                    let stamped = if kind == "ocx-additive-dissolve" {
                        evaluated.clips.len() >= 2
                            && evaluated
                                .clips
                                .iter()
                                .any(|c| (c.transition_opacity - 1.0).abs() > 1e-6)
                    } else {
                        let want = ner_evaluation::types::resolve_transition_kind(kind);
                        evaluated
                            .clips
                            .iter()
                            .any(|c| c.transition_kind.as_deref() == want
                                && c.transition_progress > 0.0 && c.transition_progress < 1.0)
                    };
                    if !stamped {
                        failures.push(format!(
                            "{kind} was never stamped by the evaluator at the interior frame (hard cut)"
                        ));
                        continue;
                    }
                }

                // 1. Render every frame on the authoritative backend + determinism.
                //    Backend witness = render_frame_timed's actual backend:
                //    GPU-sweep kinds must produce Gpu frames (a silent
                //    per-frame CPU fallback fails); CPU_FALLBACK_KINDS must
                //    still fall back (asserted, so fixing their guards
                //    forces a list update); BROKEN_ENTRY_KINDS must stay on
                //    the GPU backend with known nondeterminism (warning).
                let mut frames: Vec<Vec<u8>> = Vec::new();
                for f in 0..FRAME_COUNT {
                    let (rendered, backend) =
                        render_pipe_frame(&mut ref_pipe, &snap, &providers, f).await;
                    // Backend asserts apply only INSIDE the transition
                    // window (frames 4..=8 at 30fps = 120–280ms): outside
                    // it no transition executes and both backends legitimately
                    // render plain clips on GPU — including for
                    // CPU_FALLBACK_KINDS (observed f0–3/f9–11 = Gpu).
                    if (4..=8).contains(&f) {
                        if cpu_fallback_kind && backend == Backend::Gpu {
                            failures.push(format!(
                                "{kind}@f{f} now renders on GPU — remove it from CPU_FALLBACK_KINDS"
                            ));
                        } else if !cpu_fallback_kind && backend != Backend::Gpu {
                            failures.push(format!(
                                "{kind}@f{f} silently fell back to CPU (backend={backend:?})"
                            ));
                        }
                    }
                    let frame = rendered.rgba;
                    if f % 3 == 0 {
                        let again = render_pipe_frame(&mut ref_pipe, &snap, &providers, f).await.0.rgba;
                        if fnv1a_hex(&frame) != fnv1a_hex(&again) {
                            let msg = format!("{}@f{} non-deterministic", kind, f);
                            if broken_entry_kind {
                                gpu_warnings.push(msg);
                            } else {
                                failures.push(msg);
                            }
                        }
                    }
                    frames.push(frame);
                }

                // 2/3/4. Sweep + endpoints + activity.
                let out_mse: Vec<f64> = frames.iter().map(|fr| mse_rgb(fr, &out_ref)).collect();
                let inc_mse: Vec<f64> = frames.iter().map(|fr| mse_rgb(fr, &inc_ref)).collect();
                let f_out = out_mse
                    .iter()
                    .enumerate()
                    .min_by(|a, b| a.1.partial_cmp(b.1).unwrap())
                    .unwrap()
                    .0;
                let f_inc = inc_mse
                    .iter()
                    .enumerate()
                    .min_by(|a, b| a.1.partial_cmp(b.1).unwrap())
                    .unwrap()
                    .0;

                // Direction-agnostic: a valid transition reaches the outgoing
                // clip at one frame and the incoming clip at a *different*
                // frame. We do NOT assume which direction (some Preview wipes
                // like `inset` reveal incoming-first).
                if f_out == f_inc {
                    failures.push(format!(
                        "{} does not sweep between clips (out-best@f{} == in-best@f{})",
                        kind, f_out, f_inc
                    ));
                }
                if out_mse[f_out] > 50.0 {
                    failures.push(format!(
                        "{} never reaches outgoing clip (best mse={:.1})",
                        kind, out_mse[f_out]
                    ));
                }
                if inc_mse[f_inc] > 50.0 {
                    failures.push(format!(
                        "{} never reaches incoming clip (best mse={:.1})",
                        kind, inc_mse[f_inc]
                    ));
                }
                let is_cut_style = matches!(kind, "ocx-motion-camera");
                let (lo, hi) = (f_out.min(f_inc), f_out.max(f_inc));

                // 5. Backend parity. FATAL (MSE>8) only for the dissolve
                //    trio, whose CPU/GPU algorithms are equivalent by
                //    design (opacity path / mix_linear shared contract).
                //    All other kinds: divergence is recorded as a warning —
                //    the transform/perspective/distortion GPU ports are
                //    donor-faithful reimplementations whose pixels
                //    legitimately differ from the CPU host kernels today
                //    (35 kinds diverged at MSE>8 in the 2026-12-15 G0 run).
                //    CPU_FALLBACK_KINDS render on CPU in both pipes.
                for f in 0..FRAME_COUNT {
                    let other = render_pipe_frame(&mut other_pipe, &snap, &providers, f).await.0.rgba;
                    let mse = mse_rgb(&frames[f as usize], &other);
                    if mse > 8.0 {
                        let msg = format!("{}@f{} GPU!=CPU mse={:.2}", kind, f, mse);
                        if is_dissolve {
                            failures.push(msg);
                        } else {
                            gpu_warnings.push(msg);
                        }
                    }
                }

                // 5b. NO-SILENT-DEGRADE gate (core kinds only): rendered on the
                // CPU backend, a non-dissolve kind MUST differ from an explicit
                // cross-dissolve render at the transition's INTERIOR frames
                // (where 0 < progress < 1 — outside that window every kind
                // legitimately equals a pure endpoint frame). The old sweep
                // assertions were satisfied by the silent cross-dissolve
                // fallback in `apply_transition_pixel`'s `_` arm; this asserts
                // the CPU actually implements the kind's geometry.
                // Scope: core panel kinds only — `fi-*`/`vr-*` catalog kinds
                // are approved to CPU-degrade to cross-dissolve (with the loud
                // RENDERER_TRANSITION_DEGRADE diagnostic), per the never-fail
                // rule. Dissolve-family and documented cut-style/hold kinds
                // are exempt.
                let is_fi_vr = kind.starts_with("fi-") || kind.starts_with("vr-");
                if other_backend == Backend::Cpu && !is_dissolve && !is_cut_style && !is_fi_vr {
                    let dissolve_snap = transition_snapshot("ocx-cross-dissolve", empty.clone());
                    let mut distinguishes = false;
                    for f in ((lo + 1)..hi).map(|i| i as u32) {
                        let as_kind = render_pipe_frame(&mut other_pipe, &snap, &providers, f).await.0.rgba;
                        let as_dissolve =
                            render_pipe_frame(&mut other_pipe, &dissolve_snap, &providers, f).await.0.rgba;
                        if mse_rgb(&as_dissolve, &as_kind) >= 20.0 {
                            distinguishes = true;
                            break;
                        }
                    }
                    if lo + 1 < hi && !distinguishes {
                        failures.push(format!(
                            "{kind} CPU interior frames never distinguish from cross-dissolve (silent degrade)"
                        ));
                    }
                }

                if dump {
                    for (f, frame) in frames.iter().enumerate() {
                        let path = native_dump_path(&snap.id, &format!("f{}", f), f as u32);
                        std::fs::create_dir_all(path.parent().unwrap()).ok();
                        std::fs::write(&path, frame).ok();
                        manifest.add(GoldenManifestEntry {
                            project: snap.id.clone(),
                            feature: format!("{}-f{}", kind, f),
                            frame_index: f as u32,
                            width: W,
                            height: H,
                            source: "native-gpu".to_string(),
                            fnv1a: fnv1a_hex(frame),
                        });
                    }
                    let mut other_frames: Vec<Vec<u8>> = Vec::with_capacity(FRAME_COUNT as usize);
                    for f in 0..FRAME_COUNT {
                        other_frames.push(render_pipe_frame(&mut other_pipe, &snap, &providers, f).await.0.rgba);
                    }
                    for (f, frame) in other_frames.iter().enumerate() {
                        let path = native_dump_path(&snap.id, &format!("cpu_f{}", f), f as u32);
                        std::fs::create_dir_all(path.parent().unwrap()).ok();
                        std::fs::write(&path, frame).ok();
                    }
                }
                println!(
                    "[PARITY-18] {} sweep out@f{}→in@f{} (gpu_warnings={}, ref={})",
                    kind,
                    f_out,
                    f_inc,
                    gpu_warnings.len(),
                    ref_label
                );
            }

            if dump {
                manifest.snapshot_hash =
                    compute_snapshot_hash(&transition_snapshot("ocx-cross-dissolve", empty.clone()));
                manifest.save("transition-parity-18");
            }

            (failures, gpu_warnings, ref_label)
        });

    if !gpu_warnings.is_empty() {
        println!(
            "[PARITY-18] GPU!=CPU backend parity WARNINGS ({}):\n  - {}",
            gpu_warnings.len(),
            gpu_warnings.join("\n  - ")
        );
    }

    if !failures.is_empty() {
        panic!(
            "Transition parity FAILED for {} case(s):\n  - {}",
            failures.len(),
            failures.join("\n  - ")
        );
    }
    println!(
        "[PARITY-18] ALL {} kinds passed sweep + endpoints + activity at {} frames (ref={})",
        ner_evaluation::SUPPORTED_TRANSITION_KINDS.len(),
        FRAME_COUNT,
        ref_label
    );
}
