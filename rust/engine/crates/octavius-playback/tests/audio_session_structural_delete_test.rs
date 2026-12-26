//! Stage 1 render-level check: after a structural delete the replacement audio
//! plan must not contain the deleted clip's PCM, including in the gap it used
//! to occupy. The native side swaps to this replacement after pausing the old
//! session (covered by the editor's structural-invalidation contract).

use octavius_core::model::{AppliedEffect, Project, TimeRange};
use octavius_playback::audio_chain::{
    project_with_audio_clip, synthesize_sine, temp_assets, write_wav,
};
use octavius_playback::audio_session::AudioSession;
use serde_json::json;

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |m, &s| m.max(s.abs()))
}

fn project_with_three_clips(dir: &std::path::Path) -> Project {
    let mut project = project_with_audio_clip(
        dir,
        "tone.wav",
        3_000.0,
        json!({ "src": "tone.wav", "volume": 100.0 }),
    );
    let mut left = project.clips.get("c1").expect("base clip").clone();
    left.display = TimeRange {
        from: 0.0,
        to: 1_000.0,
    };
    left.trim = TimeRange {
        from: 0.0,
        to: 1_000.0,
    };
    let mut middle = left.clone();
    middle.id = "c2".into();
    middle.name = "middle".into();
    middle.display = TimeRange {
        from: 1_000.0,
        to: 2_000.0,
    };
    middle.trim = TimeRange {
        from: 1_000.0,
        to: 2_000.0,
    };
    let mut right = left.clone();
    right.id = "c3".into();
    right.name = "right".into();
    right.display = TimeRange {
        from: 2_000.0,
        to: 3_000.0,
    };
    right.trim = TimeRange {
        from: 2_000.0,
        to: 3_000.0,
    };
    project.clips.insert("c1".into(), left);
    project.clips.insert("c2".into(), middle);
    project.clips.insert("c3".into(), right);
    project.tracks.get_mut("a1").expect("audio track").clip_ids =
        vec!["c1".into(), "c2".into(), "c3".into()];
    project
}

fn with_clip_gain(project: &Project, enabled: bool) -> Project {
    let mut with_effect = project.clone();
    with_effect
        .clips
        .get_mut("c1")
        .expect("audio clip")
        .applied_effects = vec![AppliedEffect {
        id: "gain-1".into(),
        kind: "amplify-gain".into(),
        params: json!({ "gainDb": 20.0 }),
        enabled,
    }];
    with_effect
}

fn render_peak(project: &Project, dir: &std::path::Path, at_ms: f64) -> f32 {
    let mut session = AudioSession::create(project, dir).expect("audio session");
    session.play_at(at_ms);
    peak(&session.render_into(2, 4_800))
}

#[test]
fn deleted_clip_is_silent_in_the_replacement_plan() {
    let dir = temp_assets("audio-delete-stage1");
    let samples = synthesize_sine(3000.0, 48_000, 440.0, 660.0, 0.5);
    write_wav(&dir.join("tone.wav"), &samples, 48_000, 2).unwrap();

    let project = project_with_audio_clip(
        &dir,
        "tone.wav",
        2000.0,
        serde_json::json!({ "src": "tone.wav", "volume": 100.0 }),
    );

    // The pre-edit expression is audible at the marker position.
    let mut live = AudioSession::create(&project, &dir).unwrap();
    live.play_at(500.0);
    let before = live.render_into(2, 4_800);
    assert!(
        peak(&before) > 0.1,
        "the fixture must produce audible audio before the delete"
    );

    // Simulate the structural deletion that forces a replacement plan.
    let mut deleted: Project = project;
    deleted.clips.remove("c1");
    deleted
        .tracks
        .get_mut("a1")
        .expect("audio track")
        .clip_ids
        .clear();

    let mut replacement = AudioSession::create(&deleted, &dir).unwrap();
    replacement.play_at(500.0);
    let after = replacement.render_into(2, 4_800);

    assert_eq!(
        replacement.clip_count(),
        0,
        "the replacement must not retain the deleted plan's clip"
    );
    assert!(
        peak(&after) < 1e-6,
        "deleted material must be silent in the replacement, got peak {}",
        peak(&after)
    );
}

#[test]
fn deleting_the_middle_clip_leaves_the_resulting_gap_silent() {
    let dir = temp_assets("audio-delete-gap-stage1");
    let samples = synthesize_sine(3_000.0, 48_000, 440.0, 660.0, 0.5);
    write_wav(&dir.join("tone.wav"), &samples, 48_000, 2).unwrap();
    let project = project_with_three_clips(&dir);

    // The middle clip is audible before the structural delete.
    let gap_peak_before = render_peak(&project, &dir, 1_500.0);
    assert!(
        gap_peak_before > 0.1,
        "the middle clip must be audible before deletion, got {gap_peak_before}"
    );

    let mut deleted = project;
    deleted.clips.remove("c2");
    deleted
        .tracks
        .get_mut("a1")
        .expect("audio track")
        .clip_ids
        .retain(|id| id != "c2");

    let mut replacement = AudioSession::create(&deleted, &dir).unwrap();
    assert_eq!(
        replacement.clip_count(),
        2,
        "only the two surviving clips may be in the replacement plan"
    );

    // The resulting hole must stay silent for its whole duration, not just
    // at the clip boundary.
    for (at_ms, frames) in [
        (1_010.0, 4_800),
        (1_250.0, 4_800),
        (1_500.0, 4_800),
        (1_750.0, 4_800),
        (1_990.0, 240),
    ] {
        replacement.play_at(at_ms);
        let gap = replacement.render_into(2, frames);
        assert!(
            peak(&gap) < 1e-6,
            "deleted gap at {at_ms} ms leaked audio: peak {}",
            peak(&gap)
        );
    }

    // The clips before and after the gap must still be audible.
    for at_ms in [500.0, 2_500.0] {
        replacement.play_at(at_ms);
        let surviving = replacement.render_into(2, 4_800);
        assert!(
            peak(&surviving) > 0.1,
            "surviving clip at {at_ms} ms became inaudible, peak {}",
            peak(&surviving)
        );
    }
}

#[test]
fn split_replacement_keeps_the_active_playback_continuous() {
    let dir = temp_assets("audio-split-stage1");
    let samples = synthesize_sine(3_000.0, 48_000, 440.0, 660.0, 0.5);
    write_wav(&dir.join("tone.wav"), &samples, 48_000, 2).unwrap();
    let project = project_with_audio_clip(
        &dir,
        "tone.wav",
        3_000.0,
        json!({ "src": "tone.wav", "volume": 100.0 }),
    );

    let mut before = AudioSession::create(&project, &dir).unwrap();
    before.play_at(1_450.0);
    let pre_split = before.render_into(2, 4_800);

    let mut split = project;
    {
        let track = split.tracks.get_mut("a1").expect("audio track");
        track.clip_ids = vec!["c1".into(), "c2".into()];
        let left = split.clips.get("c1").expect("left clip");
        let right = left.clone();
        // Move the left clip's identity to c2, leaving c1 as the left half.
        let mut left = left.clone();
        left.display = TimeRange {
            from: 0.0,
            to: 1_500.0,
        };
        left.trim = TimeRange {
            from: 0.0,
            to: 1_500.0,
        };
        split.clips.insert("c1".into(), left);
        let mut right = right;
        right.id = "c2".into();
        right.name = "right".into();
        right.display = TimeRange {
            from: 1_500.0,
            to: 3_000.0,
        };
        right.trim = TimeRange {
            from: 1_500.0,
            to: 3_000.0,
        };
        split.clips.insert("c2".into(), right);
    }

    let mut replacement = AudioSession::create(&split, &dir).unwrap();
    replacement.play_at(1_450.0);
    let post_split = replacement.render_into(2, 4_800);

    assert_eq!(replacement.clip_count(), 2);
    for (index, (a, b)) in pre_split.iter().zip(post_split.iter()).enumerate() {
        assert!(
            (a - b).abs() <= 1e-4,
            "split changed the rendered audio at sample {index}: {a} != {b}"
        );
    }
}

#[test]
fn trim_replacement_shortens_the_active_plan() {
    let dir = temp_assets("audio-trim-stage1");
    let samples = synthesize_sine(3_000.0, 48_000, 440.0, 660.0, 0.5);
    write_wav(&dir.join("tone.wav"), &samples, 48_000, 2).unwrap();
    let project = project_with_audio_clip(
        &dir,
        "tone.wav",
        3_000.0,
        json!({ "src": "tone.wav", "volume": 100.0 }),
    );

    let mut before = AudioSession::create(&project, &dir).unwrap();
    before.play_at(1_100.0);
    assert!(
        peak(&before.render_into(2, 4_800)) > 0.1,
        "the pre-trim plan must be audible past the new trim point"
    );

    let mut trimmed = project;
    let clip = trimmed.clips.get_mut("c1").expect("audio clip");
    clip.display = TimeRange {
        from: 0.0,
        to: 1_000.0,
    };
    clip.trim = TimeRange {
        from: 0.0,
        to: 1_000.0,
    };

    let mut replacement = AudioSession::create(&trimmed, &dir).unwrap();
    replacement.play_at(500.0);
    assert!(
        peak(&replacement.render_into(2, 4_800)) > 0.1,
        "the surviving part of the trimmed clip must remain audible"
    );
    replacement.play_at(1_100.0);
    assert!(
        peak(&replacement.render_into(2, 4_800)) < 1e-6,
        "the replacement must not play past the trim point"
    );
}

#[test]
fn effect_add_remove_toggle_rebuilds_the_active_plan() {
    let dir = temp_assets("audio-effect-stage1");
    let samples = synthesize_sine(2_000.0, 48_000, 440.0, 660.0, 0.05);
    write_wav(&dir.join("tone.wav"), &samples, 48_000, 2).unwrap();
    let dry_project = project_with_audio_clip(
        &dir,
        "tone.wav",
        2_000.0,
        json!({ "src": "tone.wav", "volume": 100.0 }),
    );
    let dry_peak = render_peak(&dry_project, &dir, 500.0);

    let enabled = with_clip_gain(&dry_project, true);
    let boosted_peak = render_peak(&enabled, &dir, 500.0);
    assert!(
        boosted_peak > dry_peak * 2.0,
        "adding an effect must reach the replacement plan: dry {dry_peak}, boosted {boosted_peak}"
    );

    let removed_peak = render_peak(&dry_project, &dir, 500.0);
    assert!(
        (removed_peak - dry_peak).abs() < 1e-4,
        "removing the effect must restore the dry plan: dry {dry_peak}, removed {removed_peak}"
    );

    let disabled = with_clip_gain(&dry_project, false);
    let disabled_peak = render_peak(&disabled, &dir, 500.0);
    assert!(
        (disabled_peak - dry_peak).abs() < 1e-4,
        "an added disabled effect must stay dry: dry {dry_peak}, disabled {disabled_peak}"
    );

    let re_enabled = with_clip_gain(&dry_project, true);
    let enabled_again_peak = render_peak(&re_enabled, &dir, 500.0);
    assert!(
        enabled_again_peak > dry_peak * 2.0,
        "re-enabling the effect must restore the boost: dry {dry_peak}, enabled {enabled_again_peak}"
    );
}
