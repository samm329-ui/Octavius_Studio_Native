// Link against the existing octavius_core artifact. No project files are written.
use octavius_core::model::{create_empty_project, Clip, ClipType, TimeRange};
use octavius_core::timeline_ops::resolve_overwrite_clips;

fn clip(id: &str, track: &str, from: f64, to: f64) -> Clip {
    Clip {
        id: id.into(), clip_type: ClipType::Video, track_id: track.into(), asset_id: None,
        name: id.into(), display: TimeRange { from, to }, trim: TimeRange { from: 0.0, to: to-from },
        transform: Default::default(), details: Default::default(), applied_effects: vec![],
        effect_ids: vec![], keyframe_ids: vec![], metadata: None, link_group_id: None,
        is_rotoscope_subject: false, rotoscope_source_track_id: None, rotoscope_matte_set_id: None,
        rotoscope_matte_version: None, rotoscope_matte_quality: None, label: None, is_merged: false,
        merged_clip_data: None, source_fps: None, source_duration: None, insertion_in: None, insertion_out: None,
    }
}

fn main() {
    let mut project = create_empty_project("audit");
    let track = project.tracks.values().find(|t| t.name == "V1").unwrap().id.clone();
    let mut original = clip("reverse", &track, 0.0, 1000.0);
    original.trim = TimeRange { from: 100.0, to: 1100.0 };
    original.details["reverse"] = true.into();
    original.details["speed"] = 1.0.into();
    project.clips.insert(original.id.clone(), original);
    let cutter = clip("moved", &track, 200.0, 400.0);
    project.clips.insert(cutter.id.clone(), cutter);
    project.tracks.get_mut(&track).unwrap().clip_ids.extend(["reverse".into(), "moved".into()]);
    resolve_overwrite_clips(&mut project, &["moved".into()]).unwrap();
    let head = project.clips.get("reverse").unwrap().trim;
    let tail = project.clips.values().find(|c| c.id != "reverse" && c.id != "moved").unwrap().trim;
    println!("Native head: {head:?}; tail: {tail:?}");
    println!("Expected head 900..1100; tail 100..700");
    assert_eq!(head, TimeRange { from: 100.0, to: 900.0 });
    assert_eq!(tail, TimeRange { from: 700.0, to: 1100.0 });
}
