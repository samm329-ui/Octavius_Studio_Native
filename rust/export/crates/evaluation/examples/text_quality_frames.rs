//! TXT-050 native frame evidence harness.
//!
//! Renders real typography through `evaluate_clip` + the production text
//! renderer (Skia by default) and writes PNGs under
//! `docs/text-subtitle-workstream/evidence/frames`.
//!
//! Cases:
//!   face-missing-900-italic  FontStore only has Poppins Regular; the clip
//!                            requests Poppins Black Italic.
//!   face-exact-900-italic    Same clip; FontStore has the requested face.
//!   box-stale                The clip says no background but still carries
//!                            legacy `wordBoxes`.
//!   box-after-preset         Same clip after the preset patch removed
//!                            `wordBoxes`.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use ner_evaluation::clip_eval::evaluate_clip;
use ner_evaluation::text_renderer::{render_text, FontStore};
use ner_evaluation::{EvaluatedTypography, FrameContext};
use ner_protocol::snapshot::{Background, GlobalGrading, TimeRange, Transform as SnapshotTransform};
use ner_snapshot::{Clip, ClipType, ProjectState, Track};
use serde_json::{json, Value};

const W: u32 = 1280;
const H: u32 = 720;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .expect("crate is four levels below the repository root")
        .to_path_buf()
}

fn read_font(root: &PathBuf, name: &str) -> Vec<u8> {
    std::fs::read(root.join("docs/text-subtitle-workstream/evidence/fonts").join(name))
        .unwrap_or_else(|e| panic!("read {name}: {e}"))
}

fn clip(details: Value) -> Clip {
    Clip {
        id: "txt050-clip".to_string(),
        name: "TXT-050".to_string(),
        clip_type: ClipType::Text,
        track_id: "track-1".to_string(),
        display: TimeRange { from: 0.0, to: 1000.0 },
        trim: TimeRange { from: 0.0, to: 1000.0 },
        transform: SnapshotTransform {
            // Safe-area placement for evidence only: the first pass placed
            // object top-left at (0,0), clipping ascenders on the canvas edge.
            x: 220.0,
            y: 240.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotate: 0.0,
            opacity: 1.0,
            flip_x: false,
            flip_y: false,
            anchor_x: 0.5,
            anchor_y: 0.5,
        },
        details: details.as_object().expect("details object").clone().into_iter().collect(),
        effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: false,
        merged_clip_data: vec![],
        colormatte_color: None,
    }
}

fn project() -> ProjectState {
    ProjectState {
        width: W,
        height: H,
        fps: 30.0,
        duration_ms: 1000.0,
        background: Background { bg_type: "color".to_string(), value: "#000000".to_string() },
        tracks: vec![Track {
            id: "track-1".to_string(),
            track_type: "video".to_string(),
            order: 0,
            muted: false,
            hidden: false,
            clip_ids: vec!["txt050-clip".to_string()],
            solo: false,
            effects: vec![],
        }],
        clips: vec![],
        transitions: vec![],
        keyframe_tracks: HashMap::new(),
        fonts: vec![],
        global_grading: GlobalGrading { enabled: false, params: HashMap::new() },
        total_frames: 31,
    }
}

fn evaluate(details: Value, store: &Arc<FontStore>) -> EvaluatedTypography {
    // Measurement and rasterization must use the SAME font store. With no
    // measurer the evaluator falls back to a 0.6em-per-character heuristic;
    // that produced a convincing-looking but invalid 45px word-gap artefact
    // in the first effect frame. Production (runtime/pipeline.rs, job.rs) passes
    // the font store here, so evidence must do the same.
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 0.0,
        fps: 30.0,
        width: W,
        height: H,
        cancellation: Default::default(),
        measurer: Some(store.clone()),
    };
    let clip = clip(details);
    let evaluated = evaluate_clip(&project(), &clip, &ctx, 0, true)
        .expect("clip evaluates");
    evaluated.typography.expect("clip has typography")
}

fn save(name: &str, rgba: &[u8]) -> PathBuf {
    let root = repo_root();
    let dir = root.join("docs/text-subtitle-workstream/evidence/frames");
    std::fs::create_dir_all(&dir).expect("create evidence dir");
    let path = dir.join(name);
    image::save_buffer(&path, rgba, W, H, image::ColorType::Rgba8)
        .unwrap_or_else(|e| panic!("save {name}: {e}"));
    println!("wrote {}", path.display());
    path
}

fn render(name: &str, typography: &EvaluatedTypography, store: &FontStore) {
    let mut rgba = vec![18u8, 20, 24, 255].repeat((W * H) as usize);
    render_text(&mut rgba, W, H, typography, 1.0, store, 0, true, "txt050-clip");
    save(name, &rgba);
}

fn font_clip(weight: &str) -> Value {
    json!({
        "text": "Hamburgefonstiv",
        "fontFamily": "Poppins",
        "fontWeight": weight,
        "fontStyle": "italic",
        "fontSize": 96.0,
        "color": "#ffffff",
        "textAlign": "left",
        "x": 0.0,
        "y": 0.0
    })
}

fn effect_clip() -> Value {
    // Canonical effect-layer shape consumed by the editor, SceneIR and native
    // renderer. This exercises the production stroke/shadow path, including
    // the existing legacy-painter capability fallback.
    json!({
        "text": "Outline & Shadow",
        "fontFamily": "Poppins",
        "fontWeight": "900",
        "fontStyle": "italic",
        "fontSize": 96.0,
        "color": "#ffffff",
        "textAlign": "left",
        "effects": {
            "stroke": {
                "enabled": true,
                "layers": [{
                    "color": "#0b3d91",
                    "width": 6.0,
                    "opacity": 1.0
                }]
            },
            "shadow": {
                "enabled": true,
                "layers": [{
                    "x": 10.0,
                    "y": 12.0,
                    "blur": 8.0,
                    "color": "#000000",
                    "opacity": 0.7
                }]
            }
        }
    })
}

fn box_clip() -> Value {
    // A stale per-word box carrier with the modern toggle OFF.
    json!({
        "text": "WHITE BOX GONE",
        "fontFamily": "Poppins",
        "fontWeight": "400",
        "fontStyle": "normal",
        "fontSize": 96.0,
        "color": "#ffffff",
        "textAlign": "left",
        "boxBackgroundEnabled": false,
        "boxColor": "transparent",
        "wordBoxes": {
            "0": {"boxBackgroundEnabled": true, "boxColor": "#ffffff", "boxOpacity": 1.0,
                  "boxPaddingX": 18.0, "boxPaddingY": 10.0},
            "1": {"boxBackgroundEnabled": true, "boxColor": "#ffffff", "boxOpacity": 1.0,
                  "boxPaddingX": 18.0, "boxPaddingY": 10.0},
            "2": {"boxBackgroundEnabled": true, "boxColor": "#ffffff", "boxOpacity": 1.0,
                  "boxPaddingX": 18.0, "boxPaddingY": 10.0}
        }
    })
}

fn main() {
    let root = repo_root();
    let regular = read_font(&root, "Poppins-Regular.ttf");
    let black_italic = read_font(&root, "Poppins-BlackItalic.ttf");
    let bold_italic = read_font(&root, "Poppins-BoldItalic.ttf");
    let extra_bold_italic = read_font(&root, "Poppins-ExtraBoldItalic.ttf");

    let mut regular_store = FontStore::new();
    regular_store.load_font("Poppins", 400, "normal", regular.clone());
    let regular_only = Arc::new(regular_store);
    render(
        "face-missing-900-italic.png",
        &evaluate(font_clip("900"), &regular_only),
        &regular_only,
    );

    let mut exact_store = FontStore::new();
    exact_store.load_font("Poppins", 400, "normal", regular.clone());
    exact_store.load_font("Poppins", 900, "italic", black_italic.clone());
    let exact = Arc::new(exact_store);
    render(
        "face-exact-900-italic.png",
        &evaluate(font_clip("900"), &exact),
        &exact,
    );

    let mut bold_store = FontStore::new();
    bold_store.load_font("Poppins", 700, "italic", bold_italic);
    let bold = Arc::new(bold_store);
    render(
        "face-exact-700-italic.png",
        &evaluate(font_clip("700"), &bold),
        &bold,
    );

    let mut extra_store = FontStore::new();
    extra_store.load_font("Poppins", 800, "italic", extra_bold_italic);
    let extra = Arc::new(extra_store);
    render(
        "face-exact-800-italic.png",
        &evaluate(font_clip("800"), &extra),
        &extra,
    );

    // Effects use the production path selected by the renderer's capability
    // gate. The exact Black Italic face must survive that route as well.
    let mut effects_store = FontStore::new();
    effects_store.load_font("Poppins", 400, "normal", regular.clone());
    effects_store.load_font("Poppins", 900, "italic", black_italic.clone());
    let effects_face = Arc::new(effects_store);
    render(
        "effect-outline-shadow.png",
        &evaluate(effect_clip(), &effects_face),
        &effects_face,
    );

    let stale = evaluate(box_clip(), &regular_only);
    render("box-stale.png", &stale, &regular_only);

    let mut clean_details = box_clip();
    clean_details["wordBoxes"] = json!({});
    let clean = evaluate(clean_details, &regular_only);
    render("box-after-preset.png", &clean, &regular_only);
}
