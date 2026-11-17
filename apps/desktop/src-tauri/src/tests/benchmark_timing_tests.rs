use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::preview_loop::*;
use crate::preview_pipeline::*;
use crate::*;
use octavius_playback::scene::*;

use super::helpers::*;

/// MEASUREMENT ONLY ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â no performance assertions, no tuning, no behavior
/// change anywhere in the pipeline.
///
/// Drives the REAL native frame-production path headlessly for ~10 s of
/// wall clock on the moving-pattern fixture (`verify/parity/media/clip.mp4`,
/// 2 s / 320x240 / 30 fps) and reports mean/p50/max wall time per stage:
/// snapshot build (once) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ provider fetch (ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  ffmpeg decode: every fetch is
/// cold because the 32-entry provider cache cannot hold the 60-frame
/// cycle) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ scene render, split P0 into project_to_state / eval / raster /
/// scale (the render's internal fetch hits the just-warmed entry, so the
/// splits ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  evaluate + rasterize) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ PNG encode (Fast, exactly as the
/// delivery worker calls it) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ base64 + preview-ring handoff.
///
/// `app.emit` IPC is NOT exercised headlessly (it needs a Tauri app hands
/// on a window); live it is covered by the `render-loop.emit` perf phase.
/// Run with `-- --nocapture` to see the table.
#[test]
fn measure_native_preview_stage_timings_over_10s() {
    use crate::media_providers::MediaProviderCache;
    use crate::preview_pipeline::{self, FrameControl, PreviewRing};
    use std::time::{Duration, Instant};

    const FPS: f64 = 30.0;
    const W: u32 = 320;
    const H: u32 = 240;
    const FRAMES: u64 = 60; // one full pass of the 2 s fixture per cycle

    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../verify/parity/media/clip.mp4");
    assert!(
        fixture.is_file(),
        "video fixture missing: {}",
        fixture.display()
    );
    let dir = fixture
        .parent()
        .expect("fixture has a parent")
        .to_path_buf();

    let project = timing_project_with_clip("clip.mp4");
    let media = MediaProviderCache::new(dir);
    let opened = media.snapshot(&project);
    assert!(
        opened.contains_key(&ner_evaluation::provider_key_for("clip.mp4", "c1")),
        "fixture must open under its provider_key: {:?}",
        media.failure_reason("clip.mp4")
    );

    let snap_t0 = Instant::now();
    let snapshot = match preview_pipeline::build_snapshot(
        Arc::new(project),
        &media,
        Duration::from_secs(30),
        None,
    ) {
        Ok(s) => s,
        Err(e) => panic!("generous-budget snapshot must succeed: {e}"),
    };
    let snapshot_us = snap_t0.elapsed().as_micros() as u64;
    // The exact provider map the renderer sees (same Arcs as `opened`).
    let provider = snapshot
        .providers
        .get("clip.mp4")
        .cloned()
        .expect("keyed by src verbatim");
    let snapshot = Arc::new(snapshot);

    let ring = PreviewRing::new();
    let mut fetch_us: Vec<u64> = Vec::new();
    let mut render_us: Vec<u64> = Vec::new();
    let mut project_to_state_us: Vec<u64> = Vec::new();
    let mut eval_us: Vec<u64> = Vec::new();
    let mut raster_us: Vec<u64> = Vec::new();
    let mut raster_media_us: Vec<u64> = Vec::new();
    let mut raster_effects_us: Vec<u64> = Vec::new();
    let mut raster_composite_us: Vec<u64> = Vec::new();
    let mut raster_grading_us: Vec<u64> = Vec::new();
    let mut raster_other_us: Vec<u64> = Vec::new();
    let mut c_setup_us: Vec<u64> = Vec::new();
    let mut c_loop_us: Vec<u64> = Vec::new();
    let mut c_xform_ns: Vec<u64> = Vec::new();
    let mut c_clip_ns: Vec<u64> = Vec::new();
    let mut c_sample_ns: Vec<u64> = Vec::new();
    let mut c_bounds_ns: Vec<u64> = Vec::new();
    let mut c_blend_ns: Vec<u64> = Vec::new();
    // Undiagnosed (odd) frames: untimed truth for ratio scaling.
    let mut truth_composite_us: Vec<u64> = Vec::new();
    let mut truth_loop_us: Vec<u64> = Vec::new();
    // Diagnosed (even) frames' loop span: pairs with the gross sections.
    let mut on_loop_us: Vec<u64> = Vec::new();
    let mut c_visited: Vec<u64> = Vec::new();
    let mut c_blended: Vec<u64> = Vec::new();
    let mut c_rejected: Vec<u64> = Vec::new();
    let mut scale_us: Vec<u64> = Vec::new();
    let mut encode_us: Vec<u64> = Vec::new();
    let mut png_setup_us: Vec<u64> = Vec::new();
    let mut png_header_us: Vec<u64> = Vec::new();
    let mut png_image_data_us: Vec<u64> = Vec::new();
    let mut png_writes: Vec<u64> = Vec::new();
    let mut png_out_len: Vec<u64> = Vec::new();
    let mut deliver_us: Vec<u64> = Vec::new();
    let mut b64_us: Vec<u64> = Vec::new();
    let mut slot_us: Vec<u64> = Vec::new();

    let wall_t0 = Instant::now();
    let mut n = 0u64;
    while wall_t0.elapsed() < Duration::from_secs(10) {
        let idx = n % FRAMES;
        let time_ms = idx as f64 * 1000.0 / FPS;
        // Interleave diagnosed (even) / untimed-truth (odd) frames in one
        // run so both see identical machine conditions.
        let diagnose_on = n % 2 == 0;
        ner_renderer::set_composite_section_diagnosis(diagnose_on);

        // Stage 1 ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â provider fetch (ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  ffmpeg decode; cold every frame).
        let t0 = Instant::now();
        let fetched = provider.get_frame(time_ms).expect("decode");
        fetch_us.push(t0.elapsed().as_micros() as u64);
        assert_eq!(
            fetched.data.len(),
            (fetched.width * fetched.height * 4) as usize
        );

        // Stage 2 ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â scene render, P0 splits. Calls the timed variant
        // directly with the snapshot's exact inputs: identical operations
        // to `preview_pipeline::render_frame`'s interior (which the
        // streaming test covers end to end), plus per-stage samples.
        let t0 = Instant::now();
        let (rendered, stages) =
            octavius_playback::scene::render_monitor_with_cached_resources_timed(
                &snapshot.project,
                time_ms,
                W,
                H,
                &snapshot.providers,
                &snapshot.font_store,
            )
            .expect("render");
        render_us.push(t0.elapsed().as_micros() as u64);
        project_to_state_us.push(stages.project_to_state_us);
        eval_us.push(stages.eval_us);
        raster_us.push(stages.raster_us);
        raster_media_us.push(stages.raster.media_fetch_us);
        raster_effects_us.push(stages.raster.effects_us);
        raster_composite_us.push(stages.raster.composite_us);
        raster_grading_us.push(stages.raster.grading_us);
        raster_other_us.push(stages.raster.other_us);
        let detail = stages.raster.composite_detail;
        c_setup_us.push(detail.setup_us);
        c_loop_us.push(detail.loop_us);
        if diagnose_on {
            c_xform_ns.push(detail.xform_ns);
            c_clip_ns.push(detail.clip_ns);
            c_sample_ns.push(detail.sample_ns);
            c_bounds_ns.push(detail.bounds_ns);
            c_blend_ns.push(detail.blend_ns);
            on_loop_us.push(detail.loop_us);
        } else {
            truth_composite_us.push(stages.raster.composite_us);
            truth_loop_us.push(detail.loop_us);
        }
        c_visited.push(detail.visited);
        c_blended.push(detail.blend_normal + detail.blend_additive + detail.blend_dissolve);
        c_rejected
            .push(detail.crop_reject + detail.mask_reject + detail.alpha0 + detail.oob_reject);
        scale_us.push(stages.scale_us);

        // Stage 3 ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â PNG encode (Fast), exactly as the delivery worker does.
        // Timed variant: byte-identical path, sub-stage timers observed.
        let t0 = Instant::now();
        let (png, png_timings) =
            encode_rgba_to_png_timed(&rendered.rgba, rendered.width, rendered.height)
                .expect("encode");
        encode_us.push(t0.elapsed().as_micros() as u64);
        png_setup_us.push(png_timings.setup_us());
        png_header_us.push(png_timings.header_us());
        png_image_data_us.push(png_timings.image_data_us());
        png_writes.push(png_timings.writer_writes());
        png_out_len.push(png_timings.output_len());
        assert_eq!(
            png_timings.writer_bytes(),
            png_timings.output_len(),
            "every byte through the writer must land in the buffer"
        );

        // Stage 4 ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â base64 + preview-ring handoff (IPC emit excluded).
        // Timed separately to prove base64 lives outside `encode(png)`.
        let t0 = Instant::now();
        let b64_t0 = Instant::now();
        let _png_base64 = base64::engine::general_purpose::STANDARD.encode(&png);
        b64_us.push(b64_t0.elapsed().as_micros() as u64);
        let slot_t0 = Instant::now();
        ring.publish(
            preview_pipeline::RenderedFrame {
                key: preview_pipeline::PreviewFrameKey::at_time(time_ms, FPS, W, H),
                time_ms,
                width: rendered.width,
                height: rendered.height,
                rgba: Vec::new(),
                texture: None,
                before_texture: None,
                device_generation: None,
                encoded_png: Some(png),
                skipped_sources: Vec::new(),
            },
            FrameControl::new(idx, (time_ms * 1000.0).round() as i64, 0, 0),
        )
        .expect("test frame publishes");
        let taken = ring.take_frame().expect("just published");
        slot_us.push(slot_t0.elapsed().as_micros() as u64);
        // Key round-trips through float time and back; allow the known
        // ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â±1 quantization bound (same class as the pinned floor/round test).
        assert!(
            (taken.key.frame_index as i64 - idx as i64).abs() <= 1,
            "ring must return the published frame: got {} want {idx}",
            taken.key.frame_index,
        );
        deliver_us.push(t0.elapsed().as_micros() as u64);

        n += 1;
    }
    ner_renderer::set_composite_section_diagnosis(false);

    assert!(!fetch_us.is_empty(), "must have produced frames");
    assert_eq!(fetch_us.len(), render_us.len());
    assert_eq!(fetch_us.len(), project_to_state_us.len());
    assert_eq!(fetch_us.len(), eval_us.len());
    assert_eq!(fetch_us.len(), raster_us.len());
    assert_eq!(fetch_us.len(), raster_media_us.len());
    assert_eq!(fetch_us.len(), raster_effects_us.len());
    assert_eq!(fetch_us.len(), raster_composite_us.len());
    assert_eq!(fetch_us.len(), raster_grading_us.len());
    assert_eq!(fetch_us.len(), raster_other_us.len());
    assert_eq!(fetch_us.len(), c_setup_us.len());
    assert_eq!(fetch_us.len(), c_loop_us.len());
    // Section vectors hold even (diagnosed) frames only; truth vectors
    // hold odd frames only; together they cover every frame.
    assert_eq!(c_xform_ns.len(), c_clip_ns.len());
    assert_eq!(c_xform_ns.len(), c_sample_ns.len());
    assert_eq!(c_xform_ns.len(), c_bounds_ns.len());
    assert_eq!(c_xform_ns.len(), c_blend_ns.len());
    assert_eq!(c_xform_ns.len(), on_loop_us.len());
    assert_eq!(truth_composite_us.len(), truth_loop_us.len());
    assert_eq!(
        c_xform_ns.len() + truth_composite_us.len(),
        fetch_us.len(),
        "diagnosed + truth frames must cover every frame"
    );
    assert_eq!(fetch_us.len(), c_visited.len());
    assert_eq!(fetch_us.len(), c_blended.len());
    assert_eq!(fetch_us.len(), c_rejected.len());
    assert_eq!(fetch_us.len(), scale_us.len());
    assert_eq!(fetch_us.len(), encode_us.len());
    assert_eq!(fetch_us.len(), png_setup_us.len());
    assert_eq!(fetch_us.len(), png_header_us.len());
    assert_eq!(fetch_us.len(), png_image_data_us.len());
    assert_eq!(fetch_us.len(), png_writes.len());
    assert_eq!(fetch_us.len(), png_out_len.len());
    assert_eq!(fetch_us.len(), deliver_us.len());
    assert_eq!(fetch_us.len(), b64_us.len());
    assert_eq!(fetch_us.len(), slot_us.len());

    println!("native preview stage timings ({n} frames, fixture 320x240 @30fps):");
    let (fetch_mean, _) = summarize_stage("fetch(decode)", &mut fetch_us);
    let (render_mean, _) = summarize_stage("render(scene)", &mut render_us);
    let (project_to_state_mean, _) = summarize_stage("pts(project)", &mut project_to_state_us);
    let (eval_mean, _) = summarize_stage("eval", &mut eval_us);
    let (raster_mean, _) = summarize_stage("raster", &mut raster_us);
    let (raster_media_mean, _) = summarize_stage("r.media", &mut raster_media_us);
    let (raster_effects_mean, _) = summarize_stage("r.effects", &mut raster_effects_us);
    let (raster_composite_mean, _) = summarize_stage("r.composite", &mut raster_composite_us);
    let (raster_grading_mean, _) = summarize_stage("r.grading", &mut raster_grading_us);
    let (raster_other_mean, _) = summarize_stage("r.other", &mut raster_other_us);
    let (c_setup_mean, _) = summarize_stage("c.setup", &mut c_setup_us);
    let (c_loop_mean, _) = summarize_stage("c.loop", &mut c_loop_us);
    let visited_mean = mean_of(&c_visited);
    let blended_mean = mean_of(&c_blended);
    let rejected_mean = mean_of(&c_rejected);
    println!(
        "   composite pixels: visited={visited_mean:.0} blended={blended_mean:.0} rejected={rejected_mean:.0} per frame"
    );
    let (scale_mean, _) = summarize_stage("scale", &mut scale_us);
    let (encode_mean, _) = summarize_stage("encode(png)", &mut encode_us);
    let (png_setup_mean, _) = summarize_stage("png.setup", &mut png_setup_us);
    let (png_header_mean, _) = summarize_stage("png.header", &mut png_header_us);
    let (png_image_data_mean, _) = summarize_stage("png.imgdata", &mut png_image_data_us);
    let writes_mean = mean_of(&png_writes);
    let out_len_mean = mean_of(&png_out_len);
    println!(
        "   png payload: {out_len_mean:.0} bytes/frame in {writes_mean:.0} writer writes \
         (ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â {:.1} KB/frame ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ {:.2} MB/s @30fps)",
        out_len_mean / 1024.0,
        out_len_mean * 30.0 / 1_000_000.0,
    );
    let (deliver_mean, _) = summarize_stage("deliver(slot)", &mut deliver_us);
    let (b64_mean, _) = summarize_stage("b64(encode)", &mut b64_us);
    let (slot_mean, _) = summarize_stage("slot(push+take)", &mut slot_us);
    let total = fetch_mean + render_mean + encode_mean + deliver_mean;
    println!("snapshot(build-once): {snapshot_us}us");
    println!(
        "per-frame total ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  {total:.1}us ({:.1}/s) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â fetch {:.0}% / render {:.0}% / encode {:.0}% / deliver {:.0}%",
        1_000_000.0 / total,
        100.0 * fetch_mean / total,
        100.0 * render_mean / total,
        100.0 * encode_mean / total,
        100.0 * deliver_mean / total,
    );
    let splits = project_to_state_mean + eval_mean + raster_mean + scale_mean;
    let raster_splits = raster_media_mean
        + raster_effects_mean
        + raster_composite_mean
        + raster_grading_mean
        + raster_other_mean;
    println!(
        "render(scene) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  {render_mean:.1}us vs splits ÃƒÆ’Ã…Â½Ãƒâ€šÃ‚Â£ ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  {splits:.1}us ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â project {:.0}% / eval {:.0}% / raster {:.0}% / scale {:.0}% (of total)",
        100.0 * project_to_state_mean / total,
        100.0 * eval_mean / total,
        100.0 * raster_mean / total,
        100.0 * scale_mean / total,
    );
    println!(
        "raster ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  {raster_mean:.1}us vs legs ÃƒÆ’Ã…Â½Ãƒâ€šÃ‚Â£ ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  {raster_splits:.1}us ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â media {:.0}% / effects {:.0}% / composite {:.0}% / grading {:.0}% / other {:.0}% (of total)",
        100.0 * raster_media_mean / total,
        100.0 * raster_effects_mean / total,
        100.0 * raster_composite_mean / total,
        100.0 * raster_grading_mean / total,
        100.0 * raster_other_mean / total,
    );
    println!(
        "composite ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  {raster_composite_mean:.1}us vs setup+loop ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  {:.1}us",
        c_setup_mean + c_loop_mean,
    );
    // Post-LUT section diagnosis. Gross section totals carry the per-pixel
    // timer overhead (comparable to small sections), so they are used as
    // RATIOS scaled to the untimed truth from interleaved odd frames ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â
    // never subtracted additively. `other` (visited counter, loop nest,
    // branch) is the on-frame loop/section gap minus the one start read
    // per pixel, whose cost is calibrated separately.
    let (xform_gross, _) = summarize_ns_as_us("s.xform(gross)", &mut c_xform_ns);
    let (clip_gross, _) = summarize_ns_as_us("s.clip(gross)", &mut c_clip_ns);
    let (sample_gross, _) = summarize_ns_as_us("s.sample(gross)", &mut c_sample_ns);
    let (bounds_gross, _) = summarize_ns_as_us("s.bounds(gross)", &mut c_bounds_ns);
    let (blend_gross, _) = summarize_ns_as_us("s.blend(gross)", &mut c_blend_ns);
    let gross_sum = xform_gross + clip_gross + sample_gross + bounds_gross + blend_gross;
    let (truth_composite, _) = summarize_stage("truth.composite", &mut truth_composite_us);
    let (truth_loop, _) = summarize_stage("truth.loop", &mut truth_loop_us);
    let (loop_on_mean, _) = summarize_stage("loop(diag-on)", &mut on_loop_us);
    let qpc_ns = calibrate_single_instant_ns();
    println!("   single Instant::now: {qpc_ns:.1}ns (calibrated)");
    let start_read_us = qpc_ns * 76800.0 / 1000.0;
    let gap_on = loop_on_mean - gross_sum;
    let other = (gap_on - start_read_us).max(0.0);
    let scale = (truth_loop - other).max(0.0) / gross_sum.max(1.0);
    let (xform, clip, sample, bounds, blend) = (
        xform_gross * scale,
        clip_gross * scale,
        sample_gross * scale,
        bounds_gross * scale,
        blend_gross * scale,
    );
    println!(
        "composite sections (net, us): xform={xform:.1} clip={clip:.1} sample={sample:.1} \
         bounds={bounds:.1} blend={blend:.1} other={other:.1}"
    );
    println!(
        "sections net ÃƒÆ’Ã…Â½Ãƒâ€šÃ‚Â£ ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  {:.1}us vs truth.loop ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  {truth_loop:.1}us; \
         truth.composite ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  {truth_composite:.1}us; \
         diag-on loop overhead ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  {:.1}us/frame",
        xform + clip + sample + bounds + blend + other,
        loop_on_mean - truth_loop,
    );
    println!(
        "encode(png) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  {encode_mean:.1}us vs setup+header+imgdata ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  {:.1}us",
        png_setup_mean + png_header_mean + png_image_data_mean,
    );
    println!(
        "deliver(slot) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  {deliver_mean:.1}us vs b64+slot ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  {:.1}us",
        b64_mean + slot_mean,
    );
}


/// Decode a PNG back to raw RGBA, asserting dimensions. Regression gate:
/// every benchmarked strategy must round-trip to identical pixels.
fn decode_png_to_rgba(png_bytes: &[u8], w: u32, h: u32) -> anyhow::Result<Vec<u8>> {
    let decoder = png::Decoder::new(png_bytes);
    let mut reader = decoder.read_info()?;
    assert_eq!(
        reader.info().color_type,
        png::ColorType::Rgba,
        "preview PNG must stay RGBA8"
    );
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf)?;
    assert_eq!((info.width, info.height), (w, h));
    assert_eq!(buf.len(), (w * h * 4) as usize);
    Ok(buf)
}


/// MEASUREMENT ONLY ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â PNG strategy shootout at production preview size
/// (640ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â360 RGBA, `PREVIEW_LONGEST_EDGE`). Renders real fixture frames
/// through the exact snapshot path, encodes each with every lossless
/// strategy, and asserts decoded-pixel identity for all of them. The
/// production strategy (`PREVIEW_PNG_OPTIONS`) is unchanged by this test.
/// Run with `-- --nocapture` to see the table.
#[test]
fn benchmark_png_strategies_at_production_size() {
    use std::hint::black_box;
    use std::time::{Duration, Instant};

    const W: u32 = 640;
    const H: u32 = 360;
    const REPS: u32 = 8;

    let strategies: &[(&str, PngEncodeOptions)] = &[
        ("fast+up(pinned)", PREVIEW_PNG_OPTIONS),
        (
            "fast+sub",
            PngEncodeOptions {
                filter: png::FilterType::Sub,
                ..PREVIEW_PNG_OPTIONS
            },
        ),
        (
            "fast+nofilter",
            PngEncodeOptions {
                filter: png::FilterType::NoFilter,
                ..PREVIEW_PNG_OPTIONS
            },
        ),
        (
            "fast+up",
            PngEncodeOptions {
                filter: png::FilterType::Up,
                ..PREVIEW_PNG_OPTIONS
            },
        ),
        (
            "fast+paeth",
            PngEncodeOptions {
                filter: png::FilterType::Paeth,
                ..PREVIEW_PNG_OPTIONS
            },
        ),
        (
            "fast+adaptive",
            PngEncodeOptions {
                adaptive: png::AdaptiveFilterType::Adaptive,
                ..PREVIEW_PNG_OPTIONS
            },
        ),
        (
            "default+sub",
            PngEncodeOptions {
                compression: png::Compression::Default,
                ..PREVIEW_PNG_OPTIONS
            },
        ),
    ];

    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../verify/parity/media/clip.mp4");
    assert!(fixture.is_file(), "video fixture missing");
    let dir = fixture
        .parent()
        .expect("fixture has a parent")
        .to_path_buf();
    let project = timing_project_with_clip("clip.mp4");
    let media = MediaProviderCache::new(dir);
    let snapshot = preview_pipeline::build_snapshot(
        std::sync::Arc::new(project),
        &media,
        Duration::from_secs(30),
        None,
    )
    .expect("snapshot must build");

    // Three distinct frames across the 2 s clip, rendered at 640ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â360.
    let frames: Vec<Vec<u8>> = [0.0, 666.7, 1333.3]
        .into_iter()
        .map(|time_ms| {
            octavius_playback::scene::render_monitor_with_cached_resources_timed(
                &snapshot.project,
                time_ms,
                W,
                H,
                &snapshot.providers,
                &snapshot.font_store,
            )
            .expect("render")
            .0
            .rgba
        })
        .collect();
    for rgba in &frames {
        assert_eq!(rgba.len(), (W * H * 4) as usize);
    }
    // Frames must differ (else the benchmark measures one image thrice).
    assert_ne!(frames[0], frames[1], "fixture frames must vary");

    println!(
        "png strategies ({} frames {}x{} RGBA, {} reps):",
        frames.len(),
        W,
        H,
        REPS
    );
    for (name, options) in strategies {
        // Pixel-identity gate first: every strategy decodes to the source.
        let mut sizes = Vec::with_capacity(frames.len());
        for rgba in &frames {
            let (bytes, _) =
                encode_rgba_to_png_with_options(rgba, W, H, *options).expect("encode");
            let back = decode_png_to_rgba(&bytes, W, H).expect("decode");
            assert_eq!(&back, rgba, "{name}: decoded pixels must equal source");
            sizes.push(bytes.len());
        }
        // Timed reps across all frames (interleaved, black-box sunk).
        let mut us = Vec::with_capacity((REPS as usize) * frames.len());
        for _ in 0..REPS {
            for rgba in &frames {
                let t0 = Instant::now();
                let (bytes, _) =
                    encode_rgba_to_png_with_options(rgba, W, H, *options).expect("encode");
                black_box(bytes.len());
                us.push(t0.elapsed().as_micros() as u64);
            }
        }
        us.sort_unstable();
        let n = us.len() as f64;
        let mean = us.iter().sum::<u64>() as f64 / n;
        let p50 = us[(n * 0.5) as usize] as f64;
        let size_mean = sizes.iter().sum::<usize>() as f64 / sizes.len() as f64;
        println!(
            "  {name:>14}: mean={mean:.1}us p50={p50:.1}us size={:.1}KB b64={:.1}KB",
            size_mean / 1024.0,
            size_mean * 4.0 / 3.0 / 1024.0,
        );
    }

    // Stored (no-compression) reference: deprecated API, benchmark only ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â
    // bounds the fastest-possible `write_image_data` at this size.
    for (name, filter) in [
        ("stored+sub", png::FilterType::Sub),
        ("stored+nofilter", png::FilterType::NoFilter),
    ] {
        #[allow(deprecated)]
        let options = PngEncodeOptions {
            compression: png::Compression::Rle,
            filter,
            ..PREVIEW_PNG_OPTIONS
        };
        let mut us = Vec::with_capacity((REPS as usize) * frames.len());
        let mut sizes = Vec::with_capacity(frames.len());
        for rgba in &frames {
            let (bytes, _) =
                encode_rgba_to_png_with_options(rgba, W, H, options).expect("encode");
            let back = decode_png_to_rgba(&bytes, W, H).expect("decode");
            assert_eq!(&back, rgba, "{name}: decoded pixels must equal source");
            sizes.push(bytes.len());
        }
        for _ in 0..REPS {
            for rgba in &frames {
                let t0 = Instant::now();
                let (bytes, _) =
                    encode_rgba_to_png_with_options(rgba, W, H, options).expect("encode");
                black_box(bytes.len());
                us.push(t0.elapsed().as_micros() as u64);
            }
        }
        us.sort_unstable();
        let n = us.len() as f64;
        let mean = us.iter().sum::<u64>() as f64 / n;
        let p50 = us[(n * 0.5) as usize] as f64;
        let size_mean = sizes.iter().sum::<usize>() as f64 / sizes.len() as f64;
        println!(
            "  {name:>14}: mean={mean:.1}us p50={p50:.1}us size={:.1}KB b64={:.1}KB",
            size_mean / 1024.0,
            size_mean * 4.0 / 3.0 / 1024.0,
        );
    }
}


/// One delivered preview frame in the production-scale measurement below.
#[derive(Clone, Copy)]
struct ProdEmission {
    frame_index: u64,
    time_ms: f64,
    png_len: u64,
    json_len: u64,
    png_us: u64,
    b64_us: u64,
    json_us: u64,
    fresh_encode: bool,
}


/// MEASUREMENT ONLY ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â complete production preview pipeline at the real
/// 640ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â360 streaming size (`PREVIEW_LONGEST_EDGE`), ~10 s wall clock.
///
/// Replicates the bodies of `render_worker_main` + `delivery_worker_main`
/// with the real types (`FrameScheduler`, `PreviewRing`, `FrameCache`,
/// streaming `MediaProviderCache`, `encode_rgba_to_png`, base64) at the
/// real 33.33 ms render cadence over the looping 2 s fixture: cold-pass
/// misses render + encode, warm passes serve stored bytes ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â exactly like
/// production. The one substitution is the emit link: no `AppHandle`
/// exists headless, so instead of `app.emit` the test JSON-serializes the
/// identical `PreviewFrame` payload (IPC serialization estimate). IPC
/// transport + WebView decode/paint are NOT measurable here (no display
/// in this session) and are reported as the explicit gap.
///
/// No behavior or architecture changes; all production code untouched.
#[test]
fn measure_production_preview_pipeline_at_640x360() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    const FPS: f64 = 30.0;
    const W: u32 = 640;
    const H: u32 = 360;
    const FRAMES: u64 = 60;
    const WINDOW: Duration = Duration::from_secs(10);
    const BUDGET: Duration = Duration::from_millis(33);

    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../verify/parity/media/clip.mp4");
    assert!(fixture.is_file(), "video fixture missing");
    let dir = fixture
        .parent()
        .expect("fixture has a parent")
        .to_path_buf();
    let project = timing_project_with_clip("clip.mp4");
    let media = Arc::new(MediaProviderCache::new(dir));
    let snapshot = Arc::new(
        preview_pipeline::build_snapshot(
            Arc::new(project),
            &media,
            Duration::from_secs(30),
            None,
        )
        .expect("snapshot must build"),
    );

    let scheduler = Arc::new(preview_pipeline::FrameScheduler::new());
    let ring = Arc::new(preview_pipeline::PreviewRing::new());
    let cache = Arc::new(parking_lot::Mutex::new(FrameCache::default()));
    let stop = Arc::new(AtomicBool::new(false));
    // This harness renders through the Full (export) path, so its cache
    // keys carry the canvas raster dims ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the same derivation production
    // uses for parked stills.
    let (harness_raster_w, harness_raster_h) = {
        let (canvas_w, canvas_h) = select_canvas(&snapshot.project);
        octavius_playback::scene::raster_size(canvas_w, canvas_h, PreviewQuality::Full.scale())
    };

    // Render-thread records (A: renderer production cost).
    let mut miss_project_us: Vec<u64> = Vec::new();
    let mut miss_eval_us: Vec<u64> = Vec::new();
    let mut miss_raster_us: Vec<u64> = Vec::new();
    let mut miss_composite_us: Vec<u64> = Vec::new();
    let mut miss_render_us: Vec<u64> = Vec::new();
    let mut serve_us: Vec<u64> = Vec::new();
    // (moved into the thread below)
    let render_records = std::sync::Mutex::new((
        miss_project_us,
        miss_eval_us,
        miss_raster_us,
        miss_composite_us,
        miss_render_us,
        serve_us,
        0u64, // ticks
        0u64, // cache hits
        0u64, // dropped stale
        0u64, // pushes
    ));
    let render_records = Arc::new(render_records);
    let emissions: Arc<std::sync::Mutex<Vec<ProdEmission>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));

    // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ Render thread (mirrors `render_worker_main`) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
    let (r_sched, r_ring, r_cache, r_snap, r_media, r_stop, r_rec) = (
        scheduler.clone(),
        ring.clone(),
        cache.clone(),
        snapshot.clone(),
        media.clone(),
        stop.clone(),
        render_records.clone(),
    );
    let (r_raster_w, r_raster_h) = (harness_raster_w, harness_raster_h);
    let render_thread = std::thread::Builder::new()
        .name("prod-measure-render".into())
        .spawn(move || {
            let mut next_tick = Instant::now();
            while !r_stop.load(Ordering::Relaxed) {
                let now = Instant::now();
                if let Some(remaining) = next_tick.checked_duration_since(now) {
                    if !remaining.is_zero() {
                        std::thread::sleep(remaining);
                    }
                }
                if r_stop.load(Ordering::Relaxed) {
                    break;
                }
                let loop_t0 = Instant::now();
                let mut rec = r_rec.lock().expect("render records");
                rec.6 += 1;
                let desired = match r_sched.desired_index() {
                    Some(idx) => preview_pipeline::PreviewFrameKey {
                        frame_index: idx,
                        width: W,
                        height: H,
                    },
                    None => {
                        next_tick = loop_t0 + BUDGET;
                        continue;
                    }
                };
                next_tick = loop_t0 + BUDGET;
                let cache_key = desired.to_cache_key(FPS, r_raster_w, r_raster_h);
                if r_cache.lock().contains(cache_key) {
                    if !r_sched.is_current(desired) {
                        rec.8 += 1;
                        continue;
                    }
                    let serve_t0 = Instant::now();
                    if let Some(cached) = cached_frame_rgba(&r_cache, cache_key) {
                        let time_ms = compute_time_for_frame(desired.frame_index, FPS);
                        r_ring
                            .publish(
                                preview_pipeline::RenderedFrame {
                                    key: desired,
                                    time_ms,
                                    width: cached.width,
                                    height: cached.height,
                                    rgba: cached.rgba,
                                    texture: None,
                                    before_texture: None,
                                    device_generation: None,
                                    encoded_png: None,
                                    skipped_sources: r_media.unresolved_sources(),
                                },
                                preview_pipeline::FrameControl::new(
                                    desired.frame_index,
                                    (time_ms * 1000.0).round() as i64,
                                    0,
                                    0,
                                ),
                            )
                            .expect("test frame publishes");
                        rec.9 += 1;
                    }
                    rec.5.push(serve_t0.elapsed().as_micros() as u64);
                    rec.7 += 1;
                    continue;
                }
                // Cache miss: the timed scene call has identical interior
                // to `preview_pipeline::render_frame` plus stage splits.
                let time_ms = compute_time_for_frame(desired.frame_index, FPS);
                let render_t0 = Instant::now();
                let rendered =
                    octavius_playback::scene::render_monitor_with_cached_resources_timed(
                        &r_snap.project,
                        time_ms,
                        W,
                        H,
                        &r_snap.providers,
                        &r_snap.font_store,
                    )
                    .expect("render");
                rec.4.push(render_t0.elapsed().as_micros() as u64);
                rec.0.push(rendered.1.project_to_state_us);
                rec.1.push(rendered.1.eval_us);
                rec.2.push(rendered.1.raster_us);
                rec.3.push(rendered.1.raster.composite_us);
                let body = rendered.0;
                r_cache.lock().insert(
                    cache_key,
                    RgbaFrame::new(body.width, body.height, body.rgba.clone()),
                    FPS,
                );
                r_ring
                    .publish(
                        preview_pipeline::RenderedFrame {
                            key: desired,
                            time_ms,
                            width: body.width,
                            height: body.height,
                            rgba: body.rgba,
                            texture: None,
                            before_texture: None,
                            device_generation: None,
                            encoded_png: None,
                            skipped_sources: r_media.unresolved_sources(),
                        },
                        preview_pipeline::FrameControl::new(
                            desired.frame_index,
                            (time_ms * 1000.0).round() as i64,
                            0,
                            0,
                        ),
                    )
                    .expect("test frame publishes");
                rec.9 += 1;
            }
        })
        .expect("render thread spawn");

    // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ Delivery thread (mirrors `delivery_worker_main`) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
    // `take()` + 1 ms poll instead of `take_blocking` so the thread can
    // observe shutdown; the ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€šÃ‚Â¤1 ms take latency is reported, not hidden.
    let (d_ring, d_cache, d_stop, d_emit) =
        (ring.clone(), cache.clone(), stop.clone(), emissions.clone());
    let (d_raster_w, d_raster_h) = (harness_raster_w, harness_raster_h);
    let delivery_thread = std::thread::Builder::new()
        .name("prod-measure-delivery".into())
        .spawn(move || {
            loop {
                match d_ring.take_frame() {
                    Some(frame) => {
                        // (body unchanged ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â frame processing below)
                        let png_t0 = Instant::now();
                        let (png, fresh_encode) = if let Some(bytes) = frame.encoded_png {
                            (bytes, false)
                        } else {
                            let bytes =
                                encode_rgba_to_png(&frame.rgba, frame.width, frame.height)
                                    .expect("encode");
                            d_cache.lock().set_encoded(
                                frame.key.to_cache_key(FPS, d_raster_w, d_raster_h),
                                bytes.clone(),
                            );
                            (bytes, true)
                        };
                        let png_us = png_t0.elapsed().as_micros() as u64;
                        let b64_t0 = Instant::now();
                        let png_base64 = base64::engine::general_purpose::STANDARD.encode(&png);
                        let b64_us = b64_t0.elapsed().as_micros() as u64;
                        // IPC serialization estimate: the identical wire payload
                        // serialized to JSON. Transport + WebView paint excluded.
                        let payload = PreviewFrame {
                            transport: PlaybackTransport {
                                sequence: 0,
                                playing: true,
                                playhead_ms: frame.time_ms,
                                playback_rate: 1.0,
                                loop_enabled: false,
                                loop_in_ms: 0.0,
                                loop_out_ms: 0.0,
                            },
                            width: frame.width,
                            height: frame.height,
                            png_base64,
                            frame_index: frame.key.frame_index,
                            transport_sequence: 0,
                            ring_sequence: 0,
                            generation: 0,
                            timestamp_us: (frame.time_ms.max(0.0) * 1000.0).round() as i64,
                            skipped_sources: frame.skipped_sources,
                            revision: 0,
                        };
                        let json_t0 = Instant::now();
                        let json = serde_json::to_string(&payload).expect("serialize");
                        let json_us = json_t0.elapsed().as_micros() as u64;
                        d_emit.lock().expect("emissions").push(ProdEmission {
                            frame_index: frame.key.frame_index,
                            time_ms: frame.time_ms,
                            png_len: png.len() as u64,
                            json_len: json.len() as u64,
                            png_us,
                            b64_us,
                            json_us,
                            fresh_encode,
                        });
                    }
                    // Idle poll instead of `take_frame_blocking` so shutdown is
                    // observable; the ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€šÃ‚Â¤1 ms take latency is disclosed, not
                    // hidden. After `stop`, drain the ring, then exit.
                    None => {
                        if d_stop.load(Ordering::Relaxed) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(1));
                    }
                }
            }
        })
        .expect("delivery thread spawn");

    // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ Clock (main thread): 8 ms publish cadence, 30 fps playback ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
    let wall_t0 = Instant::now();
    while wall_t0.elapsed() < WINDOW {
        let idx = (wall_t0.elapsed().as_secs_f64() * FPS) as u64 % FRAMES;
        scheduler.publish(preview_pipeline::PreviewFrameKey {
            frame_index: idx,
            width: W,
            height: H,
        });
        std::thread::sleep(Duration::from_millis(8));
    }
    stop.store(true, Ordering::Relaxed);
    render_thread.join().expect("render thread join");
    delivery_thread.join().expect("delivery thread join");
    // Drain note: takes above already flushed the ring; coalesced frames counted.
    // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ Report ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
    let rec = render_records.lock().expect("render records");
    let (ticks, hits, stale, pushes) = (rec.6, rec.7, rec.8, rec.9);
    println!("production preview @640x360 (10 s wall, 30 fps playback, looping 2 s clip):");
    println!(
        "  render ticks={ticks} cache_hits={hits} dropped_stale={stale} publishes={pushes}"
    );
    println!(
        "  ring published={} dropped={} ready={} (frames delivery never saw)",
        ring.published_count(),
        ring.dropped_count(),
        ring.ready_len(),
    );
    let mut v = rec.4.clone();
    summarize_stage("A.miss render", &mut v);
    let mut v = rec.0.clone();
    summarize_stage("A.miss project", &mut v);
    let mut v = rec.1.clone();
    summarize_stage("A.miss eval", &mut v);
    let mut v = rec.2.clone();
    summarize_stage("A.miss raster", &mut v);
    let mut v = rec.3.clone();
    summarize_stage("A.miss composite", &mut v);
    let mut v = rec.5.clone();
    summarize_stage("A.hit serve", &mut v);

    let emit = emissions.lock().expect("emissions");
    let mut png_fresh: Vec<u64> = emit
        .iter()
        .filter(|e| e.fresh_encode)
        .map(|e| e.png_us)
        .collect();
    let mut png_stored: Vec<u64> = emit
        .iter()
        .filter(|e| !e.fresh_encode)
        .map(|e| e.png_us)
        .collect();
    let mut b64: Vec<u64> = emit.iter().map(|e| e.b64_us).collect();
    let mut json: Vec<u64> = emit.iter().map(|e| e.json_us).collect();
    if !png_fresh.is_empty() {
        summarize_stage("B.png fresh-encode", &mut png_fresh);
    }
    if !png_stored.is_empty() {
        summarize_stage("B.png stored-serve", &mut png_stored);
    }
    summarize_stage("B.base64", &mut b64);
    summarize_stage("B.json(ipc-est)", &mut json);

    let n = emit.len() as f64;
    let wall_s = wall_t0.elapsed().as_secs_f64();
    let last_ms = emit.iter().map(|e| e.time_ms).fold(f64::MIN, f64::max);
    // Loop passes completed (emission order): the span saturates at one
    // loop, so count wrap-arounds for the true covered timeline.
    let mut passes = 1u64;
    let mut prev_idx = emit.first().map(|e| e.frame_index).unwrap_or(0);
    for e in emit.iter().skip(1) {
        if e.frame_index < prev_idx {
            passes += 1;
        }
        prev_idx = e.frame_index;
    }
    let covered_ms = (passes - 1) as f64 * (FRAMES as f64 * 1000.0 / FPS) + last_ms;
    let png_kb = emit.iter().map(|e| e.png_len).sum::<u64>() as f64 / n.max(1.0) / 1024.0;
    let json_kb = emit.iter().map(|e| e.json_len).sum::<u64>() as f64 / n.max(1.0) / 1024.0;
    println!(
        "C-proxy: emissions={} in {wall_s:.1}s ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ delivered {:.1}/s; \
         loop passes={passes} covered {covered_ms:.0} ms ({:.2}ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â playback rate); \
         payload {png_kb:.1} KB png / {json_kb:.1} KB json per emission",
        emit.len(),
        n / wall_s,
        covered_ms / 1000.0 / wall_s,
    );
    println!(
        "C-gap (NOT measured here): IPC transport + WebView PNG decode + paint \
         (no display in this session; hooks: delivery.emit trace, frontend img onload/rAF)."
    );
    assert!(!emit.is_empty(), "must have delivered frames");
}


/// Plain mean for count samples (measurement helper; no units printed).
fn mean_of(samples: &[u64]) -> f64 {
    samples.iter().sum::<u64>() as f64 / samples.len().max(1) as f64
}


/// Mean/p50/max for nanosecond samples, printed in microseconds.
fn summarize_ns_as_us(name: &str, samples: &mut [u64]) -> (f64, f64) {
    samples.sort_unstable();
    let n = samples.len() as f64;
    let mean_ns = samples.iter().sum::<u64>() as f64 / n;
    let p50_ns = samples[(n * 0.5) as usize] as f64;
    let p95_ns = samples[((n * 0.95).floor() as usize).min(samples.len() - 1)] as f64;
    let max_ns = samples[samples.len() - 1] as f64;
    println!(
        "{name:>14}: n={} mean={:.1}us p50={:.1}us p95={:.1}us max={:.1}us",
        samples.len(),
        mean_ns / 1000.0,
        p50_ns / 1000.0,
        p95_ns / 1000.0,
        max_ns / 1000.0,
    );
    (mean_ns / 1000.0, p50_ns / 1000.0)
}


/// Calibrate a single `Instant::now` read in nanoseconds (1M reps). Used
/// to price the one start read per pixel that falls outside all section
/// buckets (it lands in the loop/section gap).
fn calibrate_single_instant_ns() -> f64 {
    use std::hint::black_box;
    use std::time::Instant;

    const REPS: u32 = 1_000_000;
    let t0 = Instant::now();
    for _ in 0..REPS {
        black_box(Instant::now());
    }
    t0.elapsed().as_nanos() as f64 / f64::from(REPS)
}


/// Mean/p50/max printer for one stage's samples (measurement helper).
fn summarize_stage(name: &str, samples: &mut [u64]) -> (f64, f64) {
    samples.sort_unstable();
    let n = samples.len() as f64;
    let mean = samples.iter().sum::<u64>() as f64 / n;
    let p50 = samples[(n * 0.5) as usize] as f64;
    // p95 is the frame-budget number: a mean or p50 under 33 ms says
    // nothing about whether playback stutters. Nearest-rank (floor),
    // clamped to the last sample — the same definition
    // `octavius_perf_snapshot` reports, so this harness and a live session
    // are directly comparable.
    let p95 = samples[((n * 0.95).floor() as usize).min(samples.len() - 1)] as f64;
    let max = samples[samples.len() - 1] as f64;
    println!(
        "{name:>14}: n={} mean={mean:.1}us p50={p50:.1}us p95={p95:.1}us max={max:.1}us",
        samples.len(),
    );
    (mean, p50)
}


/// Single-clip video project over the moving-pattern fixture, canvas sized
/// to the clip so it fills the frame exactly.
fn timing_project_with_clip(src: &str) -> octavius_core::model::Project {
    let mut project = octavius_core::model::create_empty_project("preview-timing");
    for seq in project.sequences.values_mut() {
        seq.canvas = octavius_core::model::CanvasSize {
            width: 320,
            height: 240,
        };
    }
    let track_id = project
        .sequences
        .values()
        .next()
        .and_then(|seq| {
            seq.track_ids.iter().find(|id| {
                project
                    .tracks
                    .get(*id)
                    .is_some_and(|t| t.track_type == octavius_core::model::TrackType::Video)
            })
        })
        .cloned()
        .expect("cold-open V1 track");
    let value = serde_json::json!({
        "id": "c1",
        "type": "video",
        "trackId": track_id,
        "display": { "from": 0.0, "to": 2000.0 },
        "trim": { "from": 0.0, "to": 2000.0 },
        "details": { "src": src, "width": 320, "height": 240 },
    });
    let clip: octavius_core::model::Clip = serde_json::from_value(value).expect("clip fixture");
    project
        .tracks
        .get_mut(&track_id)
        .expect("V1 track")
        .clip_ids
        .push("c1".to_string());
    project.clips.insert("c1".to_string(), clip);
    project
}


