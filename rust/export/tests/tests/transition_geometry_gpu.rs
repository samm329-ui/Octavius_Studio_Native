//! GPU transition geometry falsifiers (PREV-001 / G1).
//!
//! The GPU transition node historically carried no destination rectangles:
//! the builder kept only the outgoing clip's rect and the executor blended
//! both sides in a shared max-size UV space, then squeezed the result into
//! the outgoing rect. Identical full-frame pairs render correctly under
//! that contract; any pair whose incoming clip has a different position,
//! scale, or aspect is warped into the outgoing clip's geometry.
//!
//! D1 (position/scale): outgoing occupies the left half, incoming the
//! right half. At interior progress the left half must still show the
//! outgoing clip at ITS rect, and the right half the incoming clip.
//! D2 (aspect): incoming is a pillarboxed 64×72 strip inside a full-frame
//! outgoing; its internal stripe boundary must land at the incoming
//! rect's own centre, not stretched across the outgoing rect.
//!
//! Both render through the real evaluator → builder → GPU pipeline.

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

const W: u32 = 128;
const H: u32 = 72;
const FPS: f64 = 30.0;
const OUT_SRC: &str = "test://geom-out.mp4";
const IN_SRC: &str = "test://geom-in.mp4";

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
        let mut data =
            vec![0u8; (self.width * self.height * 4) as usize];
        for px in data.chunks_exact_mut(4) {
            px[0] = self.color[0];
            px[1] = self.color[1];
            px[2] = self.color[2];
            px[3] = 255;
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

/// Vertical two-stripe provider: left half `left`, right half `right`.
/// Makes horizontal stretch measurable as a boundary displacement.
struct StripeProvider {
    left: [u8; 3],
    right: [u8; 3],
    width: u32,
    height: u32,
}

impl FrameProvider for StripeProvider {
    fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }
    fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
        let mut data = vec![0u8; (self.width * self.height * 4) as usize];
        for y in 0..self.height {
            for x in 0..self.width {
                let c = if x < self.width / 2 { self.left } else { self.right };
                let i = ((y * self.width + x) * 4) as usize;
                data[i] = c[0];
                data[i + 1] = c[1];
                data[i + 2] = c[2];
                data[i + 3] = 255;
            }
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

fn video_clip(
    id: &str,
    src: &str,
    media_w: u32,
    x: f64,
    display: TimeRange,
    handle: f64,
) -> ExportClip {
    let mut details = HashMap::new();
    details.insert("src".into(), serde_json::Value::String(src.into()));
    details.insert("width".into(), serde_json::json!(media_w));
    details.insert("height".into(), serde_json::json!(H));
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
        transform: Transform {
            x,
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
        details,
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: Some(false),
        merged_clip_data: None,
    }
}

fn snapshot(out_w: u32, out_x: f64, in_w: u32, in_x: f64) -> ExportSnapshot {
    let out = video_clip(
        "out",
        OUT_SRC,
        out_w,
        out_x,
        TimeRange { from: 0.0, to: 200.0 },
        200.0,
    );
    let inc = video_clip(
        "inc",
        IN_SRC,
        in_w,
        in_x,
        TimeRange { from: 200.0, to: 400.0 },
        200.0,
    );
    ExportSnapshot {
        version: ner_protocol::snapshot::SNAPSHOT_VERSION,
        evaluator_version: 1,
        scene_revision: 1,
        id: "geom-gpu".into(),
        name: "GPU transition geometry".into(),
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
            kind: "iris-round".into(),
            outgoing_clip_id: "out".into(),
            incoming_clip_id: Some("inc".into()),
            duration_ms: 160.0,
            alignment: "center".into(),
            easing: "linear".into(),
            params: HashMap::new(),
            resolved_controls: HashMap::new(),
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

fn px(buf: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * W + x) * 4) as usize;
    [buf[i], buf[i + 1], buf[i + 2]]
}

async fn render_interior(
    snap: &ExportSnapshot,
    providers: &HashMap<String, Arc<dyn FrameProvider>>,
    frame_idx: u32,
) -> Vec<u8> {
    let mut pipe = RenderPipeline::with_backend(W, H, Some(Backend::Gpu)).await;
    assert!(pipe.has_gpu(), "GPU geometry tests require a GPU adapter");
    let project = ProjectState::from_snapshot(snap.clone()).expect("project");
    // Window [120,280]ms: frame 5 ≈ p=0.29 (small reveal), frame 8 ≈ p=0.92.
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
    let (rendered, _, backend) = pipe
        .render_frame_timed(&evaluated, providers)
        .expect("render_frame");
    assert_eq!(
        backend,
        Backend::Gpu,
        "geometry falsifiers must execute on GPU (no silent CPU fallback)"
    );
    rendered.rgba
}

#[tokio::test]
async fn d1_incoming_position_and_scale_are_preserved() {
    // Outgoing: 64-wide media at x=0 (left half). Incoming: 64-wide at
    // x=64 (right half). Iris reveal is centred on the INCOMING rect.
    let snap = snapshot(64, 0.0, 64, 64.0);
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        OUT_SRC.into(),
        Arc::new(SolidProvider { color: [255, 0, 0], width: 64, height: H })
            as Arc<dyn FrameProvider>,
    );
    providers.insert(
        IN_SRC.into(),
        Arc::new(StripeProvider {
            left: [0, 0, 128],
            right: [0, 0, 255],
            width: 64,
            height: H,
        }) as Arc<dyn FrameProvider>,
    );
    // Frame 5 (p≈0.29): (32,36) is outside the iris reveal (canvas-space
    // dist 0.44 > radius 0.30) so the outgoing clip must show there at its
    // OWN rect. Pre-fix both sides are squeezed into the outgoing rect and
    // (32,36) is the iris centre — incoming blue leaks into the left half.
    let buf5 = render_interior(&snap, &providers, 5).await;
    let left = px(&buf5, 32, 36);
    assert!(
        left[0] > 150 && left[2] < 80,
        "left half must show outgoing red at its own rect, got {left:?} (incoming geometry leaked/stretched)"
    );
    // Frame 8 (p≈0.92): (96,36) is inside the reveal and inside the
    // incoming rect — must show incoming content. Pre-fix it lies outside
    // the outgoing-only layer rect and renders background black.
    let buf8 = render_interior(&snap, &providers, 8).await;
    let right = px(&buf8, 96, 36);
    assert!(
        right[2] > 150 && right[0] < 80,
        "right half must show incoming blue at its own rect, got {right:?}"
    );
}

#[tokio::test]
async fn d2_incoming_aspect_is_preserved() {
    // Outgoing: full-frame 128-wide red. Incoming: 64-wide pillarbox at
    // x=16 with a vertical stripe boundary at its own centre (x=48).
    // Pre-fix the incoming texture stretches across the outgoing rect, so
    // the boundary lands at x=64 and (56,36) reads the dark stripe.
    let snap = snapshot(128, 0.0, 64, 16.0);
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        OUT_SRC.into(),
        Arc::new(SolidProvider { color: [255, 0, 0], width: 128, height: H })
            as Arc<dyn FrameProvider>,
    );
    providers.insert(
        IN_SRC.into(),
        Arc::new(StripeProvider {
            left: [0, 0, 128],
            right: [0, 0, 255],
            width: 64,
            height: H,
        }) as Arc<dyn FrameProvider>,
    );
    let buf = render_interior(&snap, &providers, 5).await;
    let inside_right = px(&buf, 56, 36);
    assert!(
        inside_right[2] > 200,
        "pixel right of incoming stripe boundary must be bright blue, got {inside_right:?} (aspect warped)"
    );
    let above = px(&buf, 56, 8);
    assert!(
        above[0] > 150 && above[2] < 80,
        "above the iris reveal the outgoing red must remain, got {above:?}"
    );
}
