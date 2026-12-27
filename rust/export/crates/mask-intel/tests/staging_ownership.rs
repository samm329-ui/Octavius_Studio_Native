use ner_mask_intel::{MatteFormat, MatteSetSpec, MatteSetStager};

fn spec() -> MatteSetSpec {
    MatteSetSpec {
        set_id: "test-set".into(), version: 1, width: 2, height: 2,
        format: MatteFormat::R8Unorm, fps: 30.0, total_frames: 2,
        expected_pts_us: vec![0, 33_333],
    }
}

#[test]
fn staging_ownership_survives_collision_and_cleans_up_on_failure() {
    let root = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    let mut first = MatteSetStager::begin(root.path(), "owned-stage", spec()).unwrap();
    first.append(0, &[42; 4]).unwrap();
    assert!(MatteSetStager::begin(root.path(), "owned-stage", spec()).is_err());
    assert!(root.path().join("owned-stage/frames/0.matte").is_file());
    assert!(first.finish(output.path()).is_err());
    assert!(!root.path().join("owned-stage").exists());
    assert!(!output.path().join("test-set/v1").exists());

    let second = MatteSetStager::begin(root.path(), "owned-stage", spec()).unwrap();
    second.abort();
    assert!(!root.path().join("owned-stage").exists());
}
