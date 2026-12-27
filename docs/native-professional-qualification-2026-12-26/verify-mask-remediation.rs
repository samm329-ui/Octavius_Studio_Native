

#[test]
#[ignore]
fn mask_remediation_source_time() {
    let (app, view) = harness();
    let path = std::env::var("OCTAVIUS_AUDIT_MASK_SOURCE").unwrap();
    {
        let state = app.state::<AppState>();
        let mut store = state.store.lock();
        store.project.clips.get_mut("b").unwrap().details["src"] = json!(path);
    }
    {
        let state = app.state::<AppState>();
        let store = state.store.lock();
        let providers = state.media.snapshot(&store.project);
        providers[&path].get_frame(0.0).unwrap();
    }
    let segment = |time: f64| invoke(&view, "octavius_mask_segment_frame", json!({
        "clipId":"b", "timeMs":time,
        "prompts":[{"type":"point","position":[0.5,0.5],"polarity":"positive"}]
    }));
    let first = segment(2250.0).unwrap();
    let second = segment(3250.0).unwrap();
    assert_eq!(first["sourceMs"], 1750.0);
    assert_eq!(second["sourceMs"], 2750.0);
    assert_eq!(first["sourcePath"], path);
    assert!(!first["backendId"].as_str().unwrap().is_empty());
    let a = first["decodedPtsMs"].as_f64().unwrap();
    let b = second["decodedPtsMs"].as_f64().unwrap();
    assert!((a - 1750.0).abs() <= 40.0, "{a}");
    assert!((b - 2750.0).abs() <= 40.0, "{b}");
    assert!(segment(1999.0).is_err());
    {
        let state = app.state::<AppState>();
        state.store.lock().project.clips.get_mut("b").unwrap().details["src"] = json!("missing-source");
    }
    assert!(segment(2250.0).is_err());
    {
        let state = app.state::<AppState>();
        let mut store = state.store.lock();
        let clip = store.project.clips.get_mut("b").unwrap();
        clip.details["reverse"] = json!(true);
        clip.details["timeRemap"] = json!(200);
        let times = crate::commands::mask_intel::resolve_mask_source_times(
            &store.project, "b", &[0.0, 250.0, 500.0]).unwrap();
        assert_eq!(times, vec![3999.5, 3500.0, 3000.0]);
        assert!(crate::commands::mask_intel::resolve_mask_source_times(
            &store.project, "b", &[f64::NAN]).is_err());
    }
    println!("mask_remediation_source_time source=1750,2750 decoded={a},{b} backend={}", first["backendId"]);
}
