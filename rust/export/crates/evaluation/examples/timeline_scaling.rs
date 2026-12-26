//! Synthetic CPU-only timeline qualification. No media decode or GPU work.
use std::collections::HashMap;
use std::time::Instant;

use ner_evaluation::{interval_index::TimelineIntervalIndex, EvaluationEngine, FrameContext};
use ner_protocol::snapshot::{Background, GlobalGrading, TimeRange, Transform};
use ner_snapshot::{Clip, ClipType, ProjectState, Track};

fn project(count: usize) -> ProjectState {
    let clips = (0..count).map(|i| {
        let id = format!("clip-{i}");
        let from = i as f64 * 250.0;
        Clip {
            id: id.clone(), name: id, clip_type: ClipType::ColorMatte,
            track_id: "video".into(), display: TimeRange { from, to: from + 500.0 },
            trim: TimeRange { from: 0.0, to: 500.0 }, transform: Transform::default(),
            details: HashMap::new(), effects: vec![], keyframe_ids: vec![],
            source_fps: None, source_duration: None, is_merged: false,
            merged_clip_data: vec![], colormatte_color: Some([50, 100, 150, 255]),
        }
    }).collect();
    let duration_ms = count as f64 * 250.0 + 500.0;
    ProjectState {
        width: 1920, height: 1080, fps: 30.0, duration_ms,
        total_frames: (duration_ms * 0.03) as u64,
        background: Background { bg_type: "color".into(), value: "#000000".into() },
        tracks: vec![Track { id: "video".into(), track_type: "video".into(), order: 0,
            muted: false, hidden: false, clip_ids: vec![], solo: false, effects: vec![] }],
        clips, transitions: vec![], keyframe_tracks: HashMap::new(), fonts: vec![],
        global_grading: GlobalGrading { enabled: false, params: HashMap::new() },
    }
}

fn context(project: &ProjectState, frame: u64, time_ms: f64) -> FrameContext {
    FrameContext { frame_index: frame, time_ms, fps: project.fps, width: project.width,
        height: project.height, cancellation: Default::default(), measurer: None }
}

fn summarize(frame: &ner_evaluation::EvaluatedFrame) -> Vec<(String, bool, i32, usize)> {
    frame.clips.iter().map(|clip| (clip.clip_id.clone(), clip.visible, clip.z_index, clip.effects.len())).collect()
}

fn main() {
    for count in [100, 2_000, 10_000] {
        let project = project(count);
        let start = Instant::now();
        let index = TimelineIntervalIndex::build(&project);
        let build_us = start.elapsed().as_micros();
        let engine = EvaluationEngine::new();
        let start = Instant::now();
        let session = engine.bind_snapshot(&project, 1);
        let bind_us = start.elapsed().as_micros();
        let mut timings = Vec::new();
        let mut max_visits = 0;
        for frame in 0..120u64 {
            let time = ((frame * 7919) % count as u64) as f64 * 250.0 + 125.0;
            let ctx = context(&project, frame, time);
            let mut visits = 0;
            index.active_candidates_counting(time, &mut visits);
            max_visits = max_visits.max(visits);
            let start = Instant::now();
            let result = session.evaluate(&ctx);
            timings.push(start.elapsed().as_nanos());
            if frame % 30 == 0 {
                assert_eq!(summarize(&result), summarize(&engine.evaluate(&project, &ctx)));
            }
        }
        drop(session);
        let mut changed = project.clone();
        changed.clips[0].display.from += 25.0;
        changed.clips[0].display.to += 25.0;
        let ctx = context(&changed, 121, 510.0);
        let start = Instant::now();
        let updated = engine.evaluate_indexed(&changed, &ctx, 2);
        let update_us = start.elapsed().as_micros();
        assert_eq!(summarize(&updated), summarize(&engine.evaluate(&changed, &ctx)));
        timings.sort_unstable();
        println!("{}", serde_json::json!({
            "clips": count, "frames": timings.len(), "index_build_us": build_us,
            "session_bind_us": bind_us, "index_retained_bytes_estimate": index.retained_bytes(),
            "max_query_nodes": max_visits, "eval_p50_ns": timings[59], "eval_p95_ns": timings[113],
            "eval_p99_ns": timings[118], "eval_max_ns": timings[119], "edit_evaluate_us": update_us,
            "full_index_builds": engine.index_build_count(), "reference_comparisons": 5
        }));
    }
}
