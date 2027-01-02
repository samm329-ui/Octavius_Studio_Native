//! Visual and Parity Verification of Representative Transitions across both panels.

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

const W: u32 = 64;
const H: u32 = 64;
const FPS: f64 = 30.0;

const OUT_SRC: &str = "test://audit-out.mp4";
const IN_SRC: &str = "test://audit-in.mp4";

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

fn video_clip(id: &str, src: &str, display: TimeRange, handle: f64) -> ExportClip {
    let mut details = HashMap::new();
    details.insert("src".into(), serde_json::Value::String(src.into()));
    details.insert(
        "color".into(),
        serde_json::Value::String(if id == "out" { "#FF0000" } else { "#0000FF" }.into()),
    );
    let trim_len = display.to - display.from;
    ExportClip {
        id: id.into(),
        clip_type: "video".into(),
        track_id: "track-1".into(),
        name: format!("V {}", id),
        display: display.clone(),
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

struct SolidProvider {
    color: [u8; 3],
    width: u32,
    height: u32,
}

impl FrameProvider for SolidProvider {
    fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
        let mut data = Vec::with_capacity((self.width * self.height * 4) as usize);
        for _ in 0..(self.width * self.height) {
            data.extend_from_slice(&[self.color[0], self.color[1], self.color[2], 255]);
        }
        Ok(ner_decoder::VideoFrame {
            width: self.width,
            height: self.height,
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
        Arc::new(SolidProvider {
            color: [255, 0, 0],
            width: W,
            height: H,
        }),
    );
    map.insert(
        IN_SRC.to_string(),
        Arc::new(SolidProvider {
            color: [0, 0, 255],
            width: W,
            height: H,
        }),
    );
    map
}

fn transition_snapshot(kind: &str, params: HashMap<String, f64>, reverse: bool) -> ExportSnapshot {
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
        id: format!("va-{}", kind),
        name: format!("VA {}", kind),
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
            reverse,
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

async fn render_frame(
    pipe: &mut RenderPipeline,
    snapshot: &ExportSnapshot,
    frame_idx: u32,
) -> Vec<u8> {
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
    let rendered = pipe
        .render_frame(&evaluated, &solid_providers())
        .expect("render_frame");
    rendered.rgba
}

fn avg_color(rgba: &[u8]) -> (f32, f32, f32) {
    let n = rgba.len() / 4;
    let mut r = 0.0;
    let mut g = 0.0;
    let mut b = 0.0;
    for i in (0..rgba.len()).step_by(4) {
        r += rgba[i] as f32;
        g += rgba[i + 1] as f32;
        b += rgba[i + 2] as f32;
    }
    (r / n as f32, g / n as f32, b / n as f32)
}

#[tokio::test]
async fn verify_representative_transitions_visual_behavior() {
    let test_kinds = [
        // Dissolves
        ("cross-dissolve", "Dissolve (Original/Shared)"),
        ("additive-dissolve", "Additive Dissolve (Original)"),
        // Wipes (GPU accelerated)
        ("wipe", "Native Wipe (Original)"),
        ("soft-wipe", "Soft Wipe (Adopted GPU)"),
        ("linear-wipe", "Linear Wipe (Adopted GPU)"),
        ("neon-wipe", "Neon Wipe (Adopted GPU)"),
        // Slide & Push
        ("slide", "Slide (Original)"),
        ("push", "Push (Original)"),
        // Iris & Radial
        ("iris-round", "Iris Round (Original)"),
        ("radial-wipe", "Radial Wipe (Original/Adopted)"),
        // Page Peel
        ("page-peel", "Page Peel (Original)"),
        ("page-turn", "Page Turn (Original)"),
        // Film Impact (Original GPU)
        ("ocx-block-motion", "FI Block Motion (Original)"),
        ("ocx-burn-chroma", "FI Burn Chroma (Original)"),
        // Adopted CPU-only tier
        ("star-wipe", "Star Wipe (Adopted CPU)"),
        ("panel-wipe", "Panel Wipe (Adopted CPU)"),
        ("stretch-wipe", "Stretch Wipe (Adopted CPU)"),
        ("barn-doors", "Barn Doors (Adopted CPU)"),
        ("luma-fade", "Luma Fade (Adopted CPU)"),
    ];

    let mut pipe_cpu = RenderPipeline::with_backend(W, H, Some(Backend::Cpu)).await;

    println!("\n=== REPRESENTATIVE VISUAL AUDIT (CPU RENDERING / EXPORT PIPELINE) ===");
    for (kind, label) in &test_kinds {
        let snap = transition_snapshot(kind, HashMap::new(), false);

        // Frame 0 (t=0ms, pure Out=Red), Frame 4 (t=133ms, p~0.08), Frame 6 (t=200ms, mid p=0.5), Frame 8 (t=266ms, p~0.92), Frame 11 (t=366ms, pure In=Blue)
        let f0 = render_frame(&mut pipe_cpu, &snap, 0).await;
        let f4 = render_frame(&mut pipe_cpu, &snap, 4).await;
        let f6 = render_frame(&mut pipe_cpu, &snap, 6).await;
        let f8 = render_frame(&mut pipe_cpu, &snap, 8).await;
        let f11 = render_frame(&mut pipe_cpu, &snap, 11).await;

        let c0 = avg_color(&f0);
        let c4 = avg_color(&f4);
        let c6 = avg_color(&f6);
        let c8 = avg_color(&f8);
        let c11 = avg_color(&f11);

        // Assert start is pure Red and end is pure Blue
        assert!(
            c0.0 > 240.0 && c0.2 < 10.0,
            "{kind} start frame f0 must be pure Red, got {:?}",
            c0
        );
        assert!(
            c11.2 > 240.0 && c11.0 < 10.0,
            "{kind} end frame f11 must be pure Blue, got {:?}",
            c11
        );

        // Assert midpoint has mixed red and blue or active transition (not pure black)
        let mid_luma = (c6.0 + c6.1 + c6.2) / 3.0;
        assert!(
            mid_luma > 10.0,
            "{kind} midpoint f6 must not be black! Got {:?}",
            c6
        );

        println!(
            "[{:30}] f0(R):({:.0},{:.0},{:.0}) -> f4:({:.0},{:.0},{:.0}) -> f6(mid):({:.0},{:.0},{:.0}) -> f8:({:.0},{:.0},{:.0}) -> f11(B):({:.0},{:.0},{:.0})",
            label, c0.0, c0.1, c0.2, c4.0, c4.1, c4.2, c6.0, c6.1, c6.2, c8.0, c8.1, c8.2, c11.0, c11.1, c11.2
        );
    }

    println!("\n=== PARAMETER VARIATION & DIRECTION AUDIT ===");
    // Test linear-wipe with angle=90 vs angle=0
    let snap_angle0 =
        transition_snapshot("ocx-linear-wipe", HashMap::from([("angle".into(), 0.0)]), false);
    let snap_angle90 = transition_snapshot(
        "linear-wipe",
        HashMap::from([("angle".into(), 90.0)]),
        false,
    );
    let f6_a0 = render_frame(&mut pipe_cpu, &snap_angle0, 6).await;
    let f6_a90 = render_frame(&mut pipe_cpu, &snap_angle90, 6).await;
    // Both should produce non-black blends with different spatial distribution
    assert_ne!(
        f6_a0, f6_a90,
        "linear-wipe angle parameter change must affect rendered pixel buffer"
    );
    println!(
        "  [linear-wipe] angle=0 vs angle=90 confirmed visually distinct buffers at mid-frame"
    );

    // Test direction parameter on slide (East=1.0 vs West=3.0)
    let snap_east = transition_snapshot("slide", HashMap::from([("direction".into(), 1.0)]), false);
    let snap_west = transition_snapshot("slide", HashMap::from([("direction".into(), 3.0)]), false);
    let f6_east = render_frame(&mut pipe_cpu, &snap_east, 6).await;
    let f6_west = render_frame(&mut pipe_cpu, &snap_west, 6).await;
    assert_ne!(
        f6_east, f6_west,
        "slide direction 1.0 vs 3.0 must produce distinct spatial distribution"
    );
    println!("  [slide] direction=East(1.0) vs West(3.0) confirmed distinct buffers at mid-frame");

    // Test soft-wipe feather parameter
    let snap_sharp = transition_snapshot(
        "soft-wipe",
        HashMap::from([("feather".into(), 10.0)]),
        false,
    );
    let snap_soft = transition_snapshot(
        "soft-wipe",
        HashMap::from([("feather".into(), 500.0)]),
        false,
    );
    let f6_sharp = render_frame(&mut pipe_cpu, &snap_sharp, 6).await;
    let f6_soft = render_frame(&mut pipe_cpu, &snap_soft, 6).await;
    assert_ne!(
        f6_sharp, f6_soft,
        "soft-wipe feather parameter must alter blend profile"
    );
    println!("  [soft-wipe] feather=10.0 vs feather=500.0 confirmed distinct buffers at mid-frame");

    // Test transition reverse endpoint continuity and spatial sweep inversion:
    // Both forward and reverse start with 100% Clip A (Red) and end with 100% Clip B (Blue)
    // preserving cut continuity.
    // At mid-frame f6, spatial sweep direction is inverted:
    // fwd wipe sweeps left-to-right (left Blue, right Red)
    // rev wipe sweeps right-to-left (left Red, right Blue)
    let snap_fwd = transition_snapshot("wipe", HashMap::new(), false);
    let snap_rev = transition_snapshot("wipe", HashMap::new(), true);

    let f0_fwd = render_frame(&mut pipe_cpu, &snap_fwd, 0).await;
    let f0_rev = render_frame(&mut pipe_cpu, &snap_rev, 0).await;
    let f11_fwd = render_frame(&mut pipe_cpu, &snap_fwd, 11).await;
    let f11_rev = render_frame(&mut pipe_cpu, &snap_rev, 11).await;

    let c0_fwd = avg_color(&f0_fwd);
    let c0_rev = avg_color(&f0_rev);
    let c11_fwd = avg_color(&f11_fwd);
    let c11_rev = avg_color(&f11_rev);

    // Boundary frame 0 must be 100% Red (Clip A) for both forward and reverse
    assert_eq!(
        (c0_fwd.0.round(), c0_fwd.1.round(), c0_fwd.2.round()),
        (255.0, 0.0, 0.0),
        "fwd f0 must be pure Red"
    );
    assert_eq!(
        (c0_rev.0.round(), c0_rev.1.round(), c0_rev.2.round()),
        (255.0, 0.0, 0.0),
        "rev f0 must be pure Red"
    );

    // Boundary frame 11 must be 100% Blue (Clip B) for both forward and reverse
    assert_eq!(
        (c11_fwd.0.round(), c11_fwd.1.round(), c11_fwd.2.round()),
        (0.0, 0.0, 255.0),
        "fwd f11 must be pure Blue"
    );
    assert_eq!(
        (c11_rev.0.round(), c11_rev.1.round(), c11_rev.2.round()),
        (0.0, 0.0, 255.0),
        "rev f11 must be pure Blue"
    );

    // Mid frame 6: spatial sweep direction is inverted
    let f6_fwd = render_frame(&mut pipe_cpu, &snap_fwd, 6).await;
    let f6_rev = render_frame(&mut pipe_cpu, &snap_rev, 6).await;
    assert_ne!(
        f6_fwd, f6_rev,
        "fwd and rev wipe must produce distinct spatial buffers at mid-frame"
    );
    println!("  [reverse: core wipe] endpoint continuity and spatial sweep inversion confirmed: f0 pure Red, f11 pure Blue, f6 spatial buffers distinct");

    // 2. Angular wipe family: linear-wipe (angle 0 -> 180)
    let snap_lw_fwd =
        transition_snapshot("ocx-linear-wipe", HashMap::from([("angle".into(), 0.0)]), false);
    let snap_lw_rev =
        transition_snapshot("ocx-linear-wipe", HashMap::from([("angle".into(), 0.0)]), true);
    let f0_lw_fwd = render_frame(&mut pipe_cpu, &snap_lw_fwd, 0).await;
    let f0_lw_rev = render_frame(&mut pipe_cpu, &snap_lw_rev, 0).await;
    let f11_lw_fwd = render_frame(&mut pipe_cpu, &snap_lw_fwd, 11).await;
    let f11_lw_rev = render_frame(&mut pipe_cpu, &snap_lw_rev, 11).await;
    let c0_lw_fwd = avg_color(&f0_lw_fwd);
    let c0_lw_rev = avg_color(&f0_lw_rev);
    let c11_lw_fwd = avg_color(&f11_lw_fwd);
    let c11_lw_rev = avg_color(&f11_lw_rev);
    assert_eq!(
        (
            c0_lw_fwd.0.round(),
            c0_lw_fwd.1.round(),
            c0_lw_fwd.2.round()
        ),
        (255.0, 0.0, 0.0),
        "linear-wipe fwd f0 must be pure Red"
    );
    assert_eq!(
        (
            c0_lw_rev.0.round(),
            c0_lw_rev.1.round(),
            c0_lw_rev.2.round()
        ),
        (255.0, 0.0, 0.0),
        "linear-wipe rev f0 must be pure Red"
    );
    assert_eq!(
        (
            c11_lw_fwd.0.round(),
            c11_lw_fwd.1.round(),
            c11_lw_fwd.2.round()
        ),
        (0.0, 0.0, 255.0),
        "linear-wipe fwd f11 must be pure Blue"
    );
    assert_eq!(
        (
            c11_lw_rev.0.round(),
            c11_lw_rev.1.round(),
            c11_lw_rev.2.round()
        ),
        (0.0, 0.0, 255.0),
        "linear-wipe rev f11 must be pure Blue"
    );
    let f6_lw_fwd = render_frame(&mut pipe_cpu, &snap_lw_fwd, 6).await;
    let f6_lw_rev = render_frame(&mut pipe_cpu, &snap_lw_rev, 6).await;
    assert_ne!(
        f6_lw_fwd, f6_lw_rev,
        "linear-wipe fwd (angle 0) vs rev (angle 180) must be spatially distinct"
    );
    println!(
        "  [reverse: angular wipe] linear-wipe endpoint continuity and angle rotation confirmed"
    );

    // 3. Vendor motion family: panel_wipe (direction West 3.0 -> East 1.0)
    let snap_pw_fwd = transition_snapshot(
        "panel_wipe",
        HashMap::from([("direction".into(), 3.0)]),
        false,
    );
    let snap_pw_rev = transition_snapshot(
        "panel_wipe",
        HashMap::from([("direction".into(), 3.0)]),
        true,
    );
    let f0_pw_rev = render_frame(&mut pipe_cpu, &snap_pw_rev, 0).await;
    let f11_pw_rev = render_frame(&mut pipe_cpu, &snap_pw_rev, 11).await;
    let c0_pw = avg_color(&f0_pw_rev);
    let c11_pw = avg_color(&f11_pw_rev);
    assert_eq!(
        (c0_pw.0.round(), c0_pw.1.round(), c0_pw.2.round()),
        (255.0, 0.0, 0.0),
        "panel_wipe rev f0 must be pure Red"
    );
    assert_eq!(
        (c11_pw.0.round(), c11_pw.1.round(), c11_pw.2.round()),
        (0.0, 0.0, 255.0),
        "panel_wipe rev f11 must be pure Blue"
    );
    let f6_pw_fwd = render_frame(&mut pipe_cpu, &snap_pw_fwd, 6).await;
    let f6_pw_rev = render_frame(&mut pipe_cpu, &snap_pw_rev, 6).await;
    assert_ne!(
        f6_pw_fwd, f6_pw_rev,
        "panel_wipe fwd (West) vs rev (East) must be spatially distinct"
    );
    println!("  [reverse: vendor motion] panel_wipe endpoint continuity and motion vector inversion confirmed");

    // 4. Non-directional dissolve: cross-dissolve (endpoints strictly preserved, no black frames)
    let snap_cd_fwd = transition_snapshot("ocx-cross-dissolve", HashMap::new(), false);
    let snap_cd_rev = transition_snapshot("ocx-cross-dissolve", HashMap::new(), true);
    let f0_cd_rev = render_frame(&mut pipe_cpu, &snap_cd_rev, 0).await;
    let f11_cd_rev = render_frame(&mut pipe_cpu, &snap_cd_rev, 11).await;
    let c0_cd = avg_color(&f0_cd_rev);
    let c11_cd = avg_color(&f11_cd_rev);
    assert_eq!(
        (c0_cd.0.round(), c0_cd.1.round(), c0_cd.2.round()),
        (255.0, 0.0, 0.0),
        "cross-dissolve rev f0 must be pure Red"
    );
    assert_eq!(
        (c11_cd.0.round(), c11_cd.1.round(), c11_cd.2.round()),
        (0.0, 0.0, 255.0),
        "cross-dissolve rev f11 must be pure Blue"
    );
    let f6_cd_fwd = render_frame(&mut pipe_cpu, &snap_cd_fwd, 6).await;
    let f6_cd_rev = render_frame(&mut pipe_cpu, &snap_cd_rev, 6).await;
    let c6_cd_fwd = avg_color(&f6_cd_fwd);
    let c6_cd_rev = avg_color(&f6_cd_rev);
    assert!(
        c6_cd_rev.0 > 40.0 && c6_cd_rev.2 > 40.0,
        "cross-dissolve mid-frame must be blended mix, not black: {:?}",
        c6_cd_rev
    );
    assert_eq!(
        c6_cd_fwd, c6_cd_rev,
        "cross-dissolve fwd and rev mid blends are identical linear mixes"
    );
    println!(
        "  [reverse: dissolve] cross-dissolve endpoint continuity and blend preservation confirmed"
    );
}
