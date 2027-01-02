//! Validation 3 — real animated-text MP4 end-to-end export.
//!
//! Deliberately-constructed project exercising every typography technology
//! at once, then verifying the full chain:
//!
//!   Preview math (golden-verified gallery engine)
//!     = L2 native evaluated state (TypographyDynamicState assertions)
//!     = L4 rendered frame pixels (luma assertions)
//!     = L6 encoded MP4 (mux + file probe)
//!
//! Text clip: font + fill + stroke + shadow + glow layers,
//! gallery IN (fadeIn) + OUT (fadeOut), per-word entry with stagger.
//! Caption clip: timed words, karaoke active state, word animation.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ner_evaluation::{CancellationToken, EvaluationEngine, FrameContext};
use ner_protocol::snapshot::{
    Background, ExportClip, ExportSnapshot, ExportTrack, GlobalGrading, TimeRange, Transform,
    SNAPSHOT_VERSION,
};
use ner_renderer::{Backend, RenderPipeline};
use ner_snapshot::ProjectState;

const W: u32 = 640;
const H: u32 = 360;
const FPS: f64 = 30.0;
const FRAMES: u32 = 10; // ~333ms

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

fn display_range() -> TimeRange {
    TimeRange {
        from: 0.0,
        to: FRAMES as f64 * 1000.0 / FPS,
    }
}

/// Animated text clip: every paint technology + gallery in/out + per-word entry.
fn animated_text_clip() -> ExportClip {
    let mut details: HashMap<String, serde_json::Value> = HashMap::new();
    details.insert("text".into(), serde_json::json!("Hello World"));
    // Timed words so the caption-style karaoke path also has data.
    details.insert(
        "words".into(),
        serde_json::json!([
            { "word": "Hello", "start": 0.0, "end": 333.0 },
            { "word": "World", "start": 0.0, "end": 333.0 }
        ]),
    );
    details.insert(
        "wordBehavior".into(),
        serde_json::json!({ "mode": "plain" }),
    );
    details.insert("fontFamily".into(), serde_json::json!("Inter"));
    details.insert("fontSize".into(), serde_json::json!(48.0));
    details.insert("fontWeight".into(), serde_json::json!(700));
    details.insert("color".into(), serde_json::json!("#FFFFFF"));
    details.insert("textAlign".into(), serde_json::json!("center"));
    // Paint technologies.
    details.insert("strokeWidth".into(), serde_json::json!(2.0));
    details.insert("strokeColor".into(), serde_json::json!("#FF0000"));
    details.insert(
        "effects".into(),
        serde_json::json!({
            "shadow": { "enabled": true, "layers": [
                { "x": 3.0, "y": 3.0, "blur": 4.0, "color": "#000000", "opacity": 0.8 }
            ]},
            "glow": { "enabled": true, "layers": [
                { "color": "#FFD700", "blur": 8.0, "opacity": 0.6 }
            ]}
        }),
    );
    // Animation technology: gallery in + out, fast (120ms floor duration).
    details.insert(
        "animations".into(),
        serde_json::json!({
            "in": { "name": "fadeIn" },
            "out": { "name": "fadeOut" }
        }),
    );
    details.insert("animDurationMs".into(), serde_json::json!(100.0));
    details.insert("impactIntensity".into(), serde_json::json!(0.5));
    details.insert("motionVariability".into(), serde_json::json!(0.5));

    ExportClip {
        id: "clip-text".into(),
        clip_type: "text".into(),
        track_id: "track-1".into(),
        name: "AnimatedText".into(),
        display: display_range(),
        trim: display_range(),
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

/// Caption clip: timecode-driven content with word animation metadata.
fn caption_clip() -> ExportClip {
    let mut details: HashMap<String, serde_json::Value> = HashMap::new();
    details.insert("text".into(), serde_json::json!("One Two"));
    details.insert(
        "words".into(),
        serde_json::json!([
            { "word": "One", "start": 0.0, "end": 166.0, "is_keyword": false },
            { "word": "Two", "start": 166.0, "end": 333.0, "is_keyword": true }
        ]),
    );
    details.insert(
        "wordBehavior".into(),
        serde_json::json!({
            "mode": "plain",
            "activeColor": "#FFE066",
            "inactiveWordOpacity": 0.4
        }),
    );
    details.insert("fontFamily".into(), serde_json::json!("Inter"));
    details.insert("fontSize".into(), serde_json::json!(40.0));
    details.insert("color".into(), serde_json::json!("#FFFFFF"));
    details.insert("textAlign".into(), serde_json::json!("center"));
    // Karaoke word animation family.
    details.insert("animation".into(), serde_json::json!("fade-in-full"));
    details.insert("animationDuration".into(), serde_json::json!(200));
    details.insert("perWordStaggerMs".into(), serde_json::json!(50));

    ExportClip {
        id: "clip-caption".into(),
        clip_type: "caption".into(),
        track_id: "track-2".into(),
        name: "Caption".into(),
        display: display_range(),
        trim: display_range(),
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

fn make_snapshot() -> ExportSnapshot {
    ExportSnapshot {
        version: SNAPSHOT_VERSION,
        evaluator_version: 1,
        scene_revision: 1,
        id: "typography-e2e".into(),
        name: "Typography E2E".into(),
        fps: FPS,
        width: W,
        height: H,
        pixel_aspect: None,
        duration_ms: FRAMES as f64 * 1000.0 / FPS,
        start_frame: 0,
        end_frame: FRAMES - 1,
        total_frames: FRAMES,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![
            ExportTrack {
                id: "track-1".into(),
                track_type: "video".into(),
                group: String::new(),
                name: "Text".into(),
                order: 0,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec!["clip-text".into()],
                format: None,
                solo: false,
                effects: vec![],
            },
            ExportTrack {
                id: "track-2".into(),
                track_type: "video".into(),
                group: String::new(),
                name: "Caption".into(),
                order: 1,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec!["clip-caption".into()],
                format: None,
                solo: false,
                effects: vec![],
            },
        ],
        clips: vec![animated_text_clip(), caption_clip()],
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

fn frame_time(frame_idx: u32) -> f64 {
    frame_idx as f64 * 1000.0 / FPS
}

#[test]
fn typography_animated_text_full_chain_to_mp4() {
    let snapshot = make_snapshot();
    let project = ProjectState::from_snapshot(snapshot.clone()).expect("snapshot valid");
    let eval = EvaluationEngine::new();

    // ── L2: evaluated animation state matches the golden-verified math ────────
    // TXT-024 (N6): single-producer gate — for gallery-consumed clips the
    // layout producer (WordLayout.anim_opacity) carries the animation and
    // evaluate_dynamic is skipped (typo.dynamic == None). Pre-TXT-024 this
    // layer asserted Producer B's container_opacity (double-folded);
    // expectation updated to the approved single-producer semantics.
    let state_at = |frame_idx: u32| -> (f64, bool) {
        let ctx = FrameContext {
            frame_index: frame_idx as u64,
            time_ms: frame_time(frame_idx),
            fps: FPS,
            width: W,
            height: H,
            cancellation: CancellationToken::new(),
            measurer: None,
        };
        let evaluated = eval.evaluate(&project, &ctx);
        let typo = evaluated
            .clips
            .iter()
            .find(|c| c.clip_id == "clip-text")
            .and_then(|c| c.typography.as_ref())
            .unwrap_or_else(|| panic!("frame {frame_idx}: text clip must evaluate"));
        (typo.words[0].anim_opacity, typo.dynamic.is_some())
    };

    let (o1, dyn1) = state_at(1); // 33ms — mid fade-in
    assert!(
        o1 > 0.0 && o1 < 1.0,
        "[L2] frame 1 must be mid-fade (got {o1})"
    );
    assert!(!dyn1, "[L2] frame 1: Producer B skipped (single-producer gate)");

    let (o4, dyn4) = state_at(4); // 133ms — in-phase settled (progress clamped at 1)
    assert!(
        (o4 - 1.0).abs() < 1e-9,
        "[L2] frame 4 must be fully faded-in (got {o4})"
    );
    assert!(!dyn4, "[L2] frame 4: Producer B skipped (single-producer gate)");

    let (o8, dyn8) = state_at(8); // 267ms — out-phase active
    assert!(
        o8 < 1.0,
        "[L2] frame 8 must be fading out (got {o8})"
    );
    assert!(!dyn8, "[L2] frame 8: Producer B skipped (single-producer gate)");
    println!(
        "[L2] animation states OK: f1={o1:.4} f4={o4:.4} f8={o8:.4} (dynamic skipped: single producer)"
    );

    // Caption karaoke: word activity flips across the timeline.
    let caption_words_at = |frame_idx: u32| {
        let ctx = FrameContext {
            frame_index: frame_idx as u64,
            time_ms: frame_time(frame_idx),
            fps: FPS,
            width: W,
            height: H,
            cancellation: CancellationToken::new(),
            measurer: None,
        };
        let evaluated = eval.evaluate(&project, &ctx);
        evaluated
            .clips
            .iter()
            .find(|c| c.clip_id == "clip-caption")
            .and_then(|c| c.typography.clone())
            .unwrap_or_else(|| panic!("frame {frame_idx}: caption typography missing"))
    };
    let early = caption_words_at(1);
    assert!(
        early.words[0].is_active && !early.words[1].is_active,
        "[L2] caption frame 1: 'One' active, 'Two' not yet"
    );
    let late = caption_words_at(7);
    assert!(
        !late.words[0].is_active && late.words[1].is_active,
        "[L2] caption frame 7: 'Two' active, 'One' past"
    );
    println!("[L2] caption karaoke timing OK");

    // ── L4/L5: render every frame on the CPU pipeline ────────────────────────
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut rendered_frames: Vec<Vec<u8>> = Vec::with_capacity(FRAMES as usize);
    rt.block_on(async {
        let mut pipeline = RenderPipeline::with_backend(W, H, Some(Backend::Cpu)).await;
        for frame_idx in 0..FRAMES {
            let ctx = FrameContext {
                frame_index: frame_idx as u64,
                time_ms: frame_time(frame_idx),
                fps: FPS,
                width: W,
                height: H,
                cancellation: CancellationToken::new(),
                measurer: None,
            };
            let evaluated = eval.evaluate(&project, &ctx);
            let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
            let rendered = pipeline
                .render_frame(&evaluated, &providers)
                .expect("render succeeds");
            rendered_frames.push(rendered.rgba);
        }
    });

    let luma = |rgba: &[u8]| -> u64 {
        rgba.chunks_exact(4)
            .map(|p| (p[0] as u64) + (p[1] as u64) + (p[2] as u64))
            .sum()
    };
    let lit_pixels = |rgba: &[u8]| -> u64 {
        rgba.chunks_exact(4)
            .filter(|p| p[0] as u16 + p[1] as u16 + p[2] as u16 > 60)
            .count() as u64
    };

    // Fade-in: near-black first frame → bright settled middle frame.
    assert!(
        luma(&rendered_frames[0]) < luma(&rendered_frames[4]),
        "[L4] fadeIn must make frame 0 dimmer than frame 4"
    );
    // Fade-out: last frame dimmer than the settled middle.
    assert!(
        luma(&rendered_frames[9]) < luma(&rendered_frames[4]),
        "[L4] fadeOut must dim the final frame"
    );
    // Text actually painted somewhere substantial.
    assert!(
        lit_pixels(&rendered_frames[4]) > 200,
        "[L4] text+stroke+glow must light up real pixels (got {})",
        lit_pixels(&rendered_frames[4])
    );
    println!(
        "[L4] pixel chain OK: luma f0={} f4={} f9={}, lit(f4)={}",
        luma(&rendered_frames[0]),
        luma(&rendered_frames[4]),
        luma(&rendered_frames[9]),
        lit_pixels(&rendered_frames[4])
    );

    // ── L6: encode + mux to a real MP4 ───────────────────────────────────────
    match ner_muxer::find_ffmpeg() {
        Ok(_) => {
            let out_dir = std::env::temp_dir().join("typography-e2e");
            std::fs::create_dir_all(&out_dir).unwrap();
            let out_path: PathBuf = out_dir.join("typography_e2e.mp4");
            let encoded: Vec<ner_encoder::EncodedChunk> = rendered_frames
                .iter()
                .enumerate()
                .map(|(i, rgba)| ner_encoder::EncodedChunk {
                    rgba: rgba.clone(),
                    width: W,
                    height: H,
                    pts: (i as f64 * 1000.0 / FPS) as u64,
                })
                .collect();
            let muxer = ner_muxer::Mp4Muxer::new(W, H, FPS as u32);
            muxer
                .mux(&encoded, None, 48_000, 2, &out_path.to_string_lossy(), None)
                .expect("[L6] MP4 mux must succeed");
            let meta = std::fs::metadata(&out_path).expect("MP4 written");
            assert!(meta.len() > 1024, "[L6] MP4 must be non-trivial");
            println!(
                "[L6] MP4 written: {} ({} bytes)",
                out_path.display(),
                meta.len()
            );
            assert!(Path::new(&out_path).exists());
        }
        Err(e) => {
            println!("[L6] ffmpeg unavailable ({e}) — render chain verified, mux skipped");
        }
    }
}
