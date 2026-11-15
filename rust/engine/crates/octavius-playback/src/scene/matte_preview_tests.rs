//! Preview ↔ export matte parity at the render-context seam.
//!
//! A rotoscope mask is a `matte`-source mask entry: its coverage comes from a
//! staged per-frame alpha sequence, never from geometry. Export installs a
//! provider for those entries (`PipelineInput::matte_provider`). These tests
//! prove the PREVIEW context honors the same contract through the same seam:
//! the staged pixels decide what the monitor shows, the clip-local timestamp
//! picks which staged frame is used, and with nothing installed the mask fails
//! loudly instead of quietly becoming a rectangle.

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use ner_mask_intel::{InMemoryMatteProvider, MatteFormat, MatteFrame, MatteInput};
use ner_renderer::FontStore;
use octavius_core::model::*;

use super::context::PreviewRenderContext;
use super::projection::project_to_state;
use super::scene_fps;

const SET: &str = "roto";
const CANVAS: u32 = 8;
/// Timeline time the preview is asked for, and the clip-local instant that
/// must map to (`display.from` is 1000 ms).
const TIMELINE_MS: f64 = 2000.0;
const CLIP_LOCAL_MS: f64 = 1000.0;

fn red_matte_clip(details: serde_json::Value) -> Clip {
    Clip {
        id: "c1".to_string(),
        clip_type: ClipType::ColorMatte,
        track_id: "v1".to_string(),
        asset_id: None,
        name: "matte".to_string(),
        display: TimeRange {
            from: 1000.0,
            to: 3000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 2000.0,
        },
        transform: Default::default(),
        details,
        applied_effects: Vec::new(),
        effect_ids: Vec::new(),
        keyframe_ids: Vec::new(),
        metadata: None,
        link_group_id: None,
        is_rotoscope_subject: false,
        rotoscope_source_track_id: None,
        rotoscope_matte_set_id: None,
        rotoscope_matte_version: None,
        rotoscope_matte_quality: None,
        label: None,
        is_merged: false,
        merged_clip_data: None,
        source_fps: None,
        source_duration: None,
        insertion_in: None,
        insertion_out: None,
    }
}

/// One red clip on an 8×8 canvas whose clip-level mask bag holds exactly the
/// matte entry `mask`.
fn project_with_matte_mask(mask: serde_json::Value) -> Project {
    let mut p = create_empty_project("matte-preview");
    p.tracks.clear();
    for seq in p.sequences.values_mut() {
        seq.track_ids.clear();
        seq.canvas.width = CANVAS;
        seq.canvas.height = CANVAS;
    }
    p.tracks.insert(
        "v1".to_string(),
        Track {
            id: "v1".to_string(),
            track_type: TrackType::Video,
            group: TrackGroup::Video,
            name: "V1".to_string(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["c1".to_string()],
            paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
        },
    );
    p.clips.insert(
        "c1".to_string(),
        red_matte_clip(serde_json::json!({
            "color": "#ff0000",
            "masks": { "masks": [mask] },
        })),
    );
    p
}

/// Canonical clip-level matte mask as the editor's staging planner writes it:
/// clip-local clock (the default), no `enabled` key, strict missing policy.
fn matte_mask(version: u64) -> serde_json::Value {
    serde_json::json!({
        "id": "m-roto",
        "type": "matte",
        "combine": "lighten",
        "opacity": 1,
        "inverted": false,
        "feather": 0,
        "points": [],
        "matteSetId": SET,
        "matteVersion": version,
        "matteTimeDomain": "clip",
        "matteWidth": CANVAS,
        "matteHeight": CANVAS,
        "matteFormat": "r8",
        "matteAlpha": "coverage",
        "missingMatte": "fail",
    })
}

/// Matte frame at the clip-local instant, `left` on the left half, `right` on
/// the right half.
fn split_matte(time_ms: f64, left: u8, right: u8) -> MatteFrame {
    let pts = MatteInput::at_ms("asset", SET, time_ms, CANVAS, CANVAS, MatteFormat::R8Unorm).pts;
    let mut data = vec![0u8; (CANVAS * CANVAS) as usize];
    for (i, px) in data.iter_mut().enumerate() {
        let x = (i as u32) % CANVAS;
        *px = if x < CANVAS / 2 { left } else { right };
    }
    MatteFrame::from_r8(CANVAS, CANVAS, pts, data, 1.0).expect("valid matte frame")
}

fn provider_with(frames: Vec<MatteFrame>) -> Arc<dyn ner_mask_intel::MatteFrameProvider> {
    let mut provider = InMemoryMatteProvider::new();
    for frame in frames {
        provider.insert(SET, frame);
    }
    Arc::new(provider)
}

fn pixel(rgba: &[u8], x: u32, y: u32) -> (u8, u8, u8, u8) {
    let i = ((y * CANVAS + x) as usize) * 4;
    (rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3])
}

fn render(
    ctx: &mut PreviewRenderContext,
    project: &Project,
) -> anyhow::Result<Option<(ner_renderer::RenderedFrame, super::SceneStageTimings)>> {
    let state = project_to_state(project);
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    let font_store = Arc::new(FontStore::new());
    let cancel = Arc::new(AtomicBool::new(false));
    ctx.render_preview_cancellable_with_state(
        &state,
        scene_fps(project),
        TIMELINE_MS,
        CANVAS,
        CANVAS,
        &providers,
        &font_store,
        &cancel,
        1.0,
    )
}

/// The staged matte — not geometry — is what the preview shows, and the frame
/// it shows is the one the CLIP-LOCAL timestamp selects.
#[test]
fn installed_provider_drives_preview_matte_coverage() {
    let project = project_with_matte_mask(matte_mask(1));

    let mut ctx = PreviewRenderContext::new();
    ctx.set_matte_provider(Some(provider_with(vec![split_matte(
        CLIP_LOCAL_MS, 255, 0,
    )])));
    let (covered, _) = render(&mut ctx, &project)
        .expect("render")
        .expect("frame must be produced");
    assert_eq!(
        pixel(&covered.rgba, 1, 1).0,
        255,
        "matte-covered column shows the red clip"
    );
    assert_eq!(
        pixel(&covered.rgba, 6, 1),
        (0, 0, 0, 255),
        "matte-excluded column shows the background"
    );

    // Same project, same timestamp, same context: only the staged pixels move.
    // Output must follow them — coverage comes from the provider, and a
    // re-seated provider replaces the old one rather than being ignored.
    let mut ctx2 = PreviewRenderContext::new();
    ctx2.set_matte_provider(None);
    ctx2.set_matte_provider(Some(provider_with(vec![split_matte(
        CLIP_LOCAL_MS, 0, 255,
    )])));
    let (flipped, _) = render(&mut ctx2, &project)
        .expect("render")
        .expect("frame must be produced");
    assert_eq!(
        pixel(&flipped.rgba, 1, 1),
        (0, 0, 0, 255),
        "the newly installed matte excludes the left column"
    );
    assert_eq!(
        pixel(&flipped.rgba, 6, 1).0,
        255,
        "and includes the right column"
    );
}

/// A matte mask with nothing staged is an ERROR, not a rectangle: preview must
/// never show pixels export could not produce.
#[test]
fn matte_mask_without_a_provider_fails_loudly() {
    let project = project_with_matte_mask(matte_mask(1));
    let mut ctx = PreviewRenderContext::new();
    let error = render(&mut ctx, &project)
        .err()
        .expect("a matte mask with no provider must fail the frame");
    let text = format!("{error:#}");
    assert!(
        text.contains(SET) || text.contains("matte"),
        "the failure must name the matte it could not resolve, got: {text}"
    );
}

/// The timestamp the provider is asked for is the clip-local instant
/// (`timeline − display.from`) when the mask declares the clip domain — the
/// same mapping export resolves, so preview and file cannot seek differently.
#[test]
fn preview_asks_the_provider_at_the_clip_local_timestamp() {
    let project = project_with_matte_mask(matte_mask(1));
    // Only the WRONG instant is staged: an exact-1µs provider lookup. The
    // rounding tolerance is 1 ms for the in-memory provider, so a frame staged
    // 900 ms away can only be reached by a clock bug.
    let mut provider = InMemoryMatteProvider::new();
    provider.insert(SET, split_matte(CLIP_LOCAL_MS + 900.0, 255, 255));
    let mut ctx = PreviewRenderContext::new();
    ctx.set_matte_provider(Some(Arc::new(provider)));
    let error = render(&mut ctx, &project)
        .err()
        .expect("the 1900 ms frame must not be served for a 1000 ms request");
    let text = format!("{error:#}");
    assert!(
        text.contains(&format!("{}us", (CLIP_LOCAL_MS * 1000.0) as i64)),
        "the failure must report the exact clip-local request, got: {text}"
    );
    assert!(
        !text.contains(&format!("{}us", (CLIP_LOCAL_MS * 1000.0 + 900.0) as i64)),
        "the preview clock must not have asked for the staged frame instead"
    );
}

/// A staged set the preview has never heard of is not an excuse to fall back:
/// an unknown set id fails the frame the same way export's provider does.
#[test]
fn unknown_matte_set_is_not_silently_ignored() {
    let mut mask = matte_mask(1).as_object().unwrap().clone();
    mask.insert("matteSetId".into(), serde_json::json!("never-staged"));
    let project = project_with_matte_mask(serde_json::Value::Object(mask));
    let mut ctx = PreviewRenderContext::new();
    ctx.set_matte_provider(Some(provider_with(vec![split_matte(
        CLIP_LOCAL_MS, 255, 255,
    )])));
    assert!(
        render(&mut ctx, &project).err().is_some(),
        "a provider that does not own the referenced set must fail the frame"
    );
}

/// The domain is honored, not assumed: a `source`-domain mask on an untrimmed,
/// 1×-speed clip resolves through the same provider seam to the same staged
/// frame the clip-domain test used.
#[test]
fn source_domain_mask_resolves_through_the_same_provider() {
    let mut mask = matte_mask(1).as_object().unwrap().clone();
    mask.insert("matteTimeDomain".into(), serde_json::json!("source"));
    let project = project_with_matte_mask(serde_json::Value::Object(mask));
    let mut ctx = PreviewRenderContext::new();
    ctx.set_matte_provider(Some(provider_with(vec![split_matte(
        CLIP_LOCAL_MS, 255, 0,
    )])));
    let (frame, _) = render(&mut ctx, &project)
        .expect("render")
        .expect("source-domain matte frame");
    assert_eq!(pixel(&frame.rgba, 1, 1).0, 255);
    assert_eq!(pixel(&frame.rgba, 6, 1), (0, 0, 0, 255));
}
