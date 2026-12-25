//! Shell-side preview ↔ export matte parity.
//!
//! The delivery bridge (`octavius_matte_stage_*`) publishes frames to disk for
//! EXPORT. These tests prove the same published set is what the NATIVE PREVIEW
//! renders: a staged set installs a preview provider, the preview renderer
//! resolves a matte mask through those exact files, and the pixels it returns
//! are the staged coverage — not geometry, not a stand-in.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use octavius_playback::scene::{project_to_state, PreviewRenderContext};

use crate::commands::mattes::{
    matte_stage_append, matte_stage_begin, matte_stage_finish, sync_preview_matte,
};
use crate::state::core::AppState;

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("octavius-preview-matte-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).expect("create test dir");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) const SET: &str = "preview-roto";
const W: u32 = 4;
const H: u32 = 2;

/// Project with one red 4×2 color matte whose clip mask is a clip-domain matte
/// reference to `SET` at `version`.
pub(crate) fn project_with_matte_mask(version: u64) -> octavius_core::model::Project {
    let mut project = octavius_core::model::create_empty_project("preview-matte");
    let mask = serde_json::json!({
        "id": "m1",
        "type": "matte",
        "combine": "lighten",
        "opacity": 1,
        "feather": 0,
        "points": [],
        "matteSetId": SET,
        "matteVersion": version,
        "matteTimeDomain": "clip",
        "matteWidth": W,
        "matteHeight": H,
        "matteFormat": "r8",
        "matteAlpha": "coverage",
        "missingMatte": "fail",
    });
    let clip: octavius_core::model::Clip = serde_json::from_value(serde_json::json!({
        "id": "c1",
        "type": "colormatte",
        "trackId": "v1",
        "display": { "from": 0.0, "to": 1000.0 },
        "trim": { "from": 0.0, "to": 1000.0 },
        "details": { "color": "#ff0000", "masks": { "masks": [mask] } }
    }))
    .expect("clip");
    for seq in project.sequences.values_mut() {
        seq.canvas.width = W;
        seq.canvas.height = H;
    }
    for track in project.tracks.values_mut() {
        track.clip_ids = vec![clip.id.clone()];
    }
    for seq in project.sequences.values_mut() {
        seq.track_ids = project.tracks.values().map(|t| t.id.clone()).collect();
    }
    project.clips.insert(clip.id.clone(), clip);
    project
}

/// The published set lives under the CURRENT project's assets directory, so the
/// project must be installed before anything is staged.
fn app_for_project(project: &octavius_core::model::Project) -> (TestDir, AppState) {
    let dir = TestDir::new();
    let app = AppState::new();
    *app.assets_base.lock() = dir.path().to_path_buf();
    {
        let mut store = app.store.lock();
        store.replace_project(project.clone());
    }
    app.sync_project_assets().expect("assets dir");
    (dir, app)
}

/// Point the clip's matte mask at `version` without changing the project's
/// identity — the only thing a version bump is allowed to touch.
fn set_mask_version(project: &mut octavius_core::model::Project, version: u64) {
    let clip = project.clips.get_mut("c1").expect("clip");
    let masks = clip.details["masks"]["masks"]
        .as_array_mut()
        .expect("mask stack");
    masks[0]["matteVersion"] = serde_json::json!(version);
}

/// Stage one 4×2 set: left two columns `left`, right two `right`, at pts 0.
fn stage_split_set(app: &AppState, version: u32, left: u8, right: u8) {
    let begin = matte_stage_begin(
        app,
        SET.into(),
        version,
        W,
        H,
        Some("r8".into()),
        30.0,
        1,
        vec![0],
    )
    .expect("begin");
    let mut bytes = Vec::new();
    for _ in 0..H {
        bytes.extend_from_slice(&[left, left, right, right]);
    }
    matte_stage_append(app, &begin.staging_id, 0, &bytes).expect("append");
    matte_stage_finish(app, &begin.staging_id).expect("finish");
}

fn pixel(rgba: &[u8], x: u32, y: u32) -> (u8, u8, u8, u8) {
    let i = ((y * W + x) as usize) * 4;
    (rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3])
}

/// Render one preview frame at t=0 through the state's installed provider.
fn render_preview(app: &AppState, project: &octavius_core::model::Project) -> Vec<u8> {
    let state = project_to_state(project);
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    let font_store = Arc::new(ner_renderer::FontStore::new());
    let cancel = Arc::new(AtomicBool::new(false));
    let mut ctx = PreviewRenderContext::new();
    ctx.set_matte_provider(app.preview_matte_provider());
    let (rendered, _) = ctx
        .render_preview_cancellable_with_state(
            &state,
            state.fps,
            0.0,
            W,
            H,
            &providers,
            &font_store,
            &cancel,
            1.0,
        )
        .expect("preview render")
        .expect("frame produced");
    rendered.rgba
}

#[test]
fn a_staged_set_installs_the_preview_provider_and_drives_preview_pixels() {
    let project = project_with_matte_mask(1);
    let (_dir, app) = app_for_project(&project);

    stage_split_set(&app, 1, 255, 0);
    let installed = sync_preview_matte(&app, false).expect("sync");
    assert!(installed, "a newly referenced set must install a provider");
    assert!(app.preview_matte_provider().is_some(), "provider is installed");

    let rgba = render_preview(&app, &project);
    assert_eq!(pixel(&rgba, 0, 0).0, 255, "staged coverage includes the left");
    assert_eq!(pixel(&rgba, 0, 1).0, 255, "on both rows");
    assert_eq!(
        pixel(&rgba, W - 1, 0),
        (0, 0, 0, 255),
        "staged zeros exclude the right — the file, not geometry, decides"
    );

    // Re-syncing without a change is a no-op (no re-seat, no cache invalidation).
    assert!(
        !sync_preview_matte(&app, false).expect("second sync"),
        "an unchanged reference set must not re-seat the provider"
    );
}

#[test]
fn a_newer_staged_version_reseats_the_preview_provider() {
    let mut project = project_with_matte_mask(1);
    let (_dir, app) = app_for_project(&project);

    stage_split_set(&app, 1, 255, 0);
    stage_split_set(&app, 2, 0, 255);
    sync_preview_matte(&app, false).expect("first sync");

    // v2 is on disk but the project still points at v1: the preview keeps
    // reading v1, and the unchanged reference set must not re-seat anything.
    assert!(
        !sync_preview_matte(&app, false).expect("sync with v2 published"),
        "referencing v1 while v2 exists changes nothing"
    );
    assert_eq!(pixel(&render_preview(&app, &project), 0, 0).0, 255);

    set_mask_version(&mut project, 2);
    {
        let mut store = app.store.lock();
        store.replace_project(project.clone());
    }
    assert!(
        sync_preview_matte(&app, false).expect("sync v2"),
        "a version bump in the references re-seats the provider"
    );
    let flipped = render_preview(&app, &project);
    assert_eq!(
        pixel(&flipped, W - 1, 0).0,
        255,
        "v2's staged pixels are what the preview shows"
    );
    assert_eq!(pixel(&flipped, 0, 0), (0, 0, 0, 255));
}

#[test]
fn referencing_a_set_that_was_never_staged_fails_loudly() {
    let project = project_with_matte_mask(7);
    let (_dir, app) = app_for_project(&project);

    assert!(
        sync_preview_matte(&app, false).expect("sync"),
        "the reference alone installs a provider"
    );
    let error = {
        let state = project_to_state(&project);
        let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
        let font_store = Arc::new(ner_renderer::FontStore::new());
        let cancel = Arc::new(AtomicBool::new(false));
        let mut ctx = PreviewRenderContext::new();
        ctx.set_matte_provider(app.preview_matte_provider());
        ctx.render_preview_cancellable_with_state(
            &state,
            state.fps,
            0.0,
            W,
            H,
            &providers,
            &font_store,
            &cancel,
            1.0,
        )
        .err()
        .expect("an unstaged set must fail the preview frame")
    };
    let text = format!("{error:#}");
    assert!(
        text.contains("not staged") || text.contains(SET),
        "the failure must say the matte is not staged, got: {text}"
    );
}

#[test]
fn forced_sync_replaces_provider_and_refreshes_same_signature_contents_and_layout() {
    use ner_mask_intel::{MatteFrameProvider, MediaTime};
    use octavius_playback::frame_cache::{FrameKey, RgbaFrame};

    let project = project_with_matte_mask(1);
    let (_dir, app) = app_for_project(&project);

    // Stage initial v1 with left=255, right=0 at pts [0].
    stage_split_set(&app, 1, 255, 0);
    assert!(sync_preview_matte(&app, false).expect("initial sync"));
    let first_provider = app.preview_matte_provider().expect("provider installed");
    assert_eq!(pixel(&render_preview(&app, &project), 0, 0).0, 255);
    assert_eq!(pixel(&render_preview(&app, &project), W - 1, 0).0, 0);

    // Populate frame_cache so we can verify no-op vs invalidation.
    let key = FrameKey::new(0, W, H);
    let rev_before = app.preview_snapshot.revision();
    {
        let mut fc = app.frame_cache.lock();
        fc.set_revision(rev_before);
        fc.insert(key, RgbaFrame::new(W, H, vec![42u8; (W * H * 4) as usize]), 30.0);
    }

    // 1. Same signature, force = false -> no-op: same Arc, unchanged revision, frame_cache intact.
    assert!(!sync_preview_matte(&app, false).expect("unchanged sync"));
    let still_same = app.preview_matte_provider().expect("provider still installed");
    assert!(Arc::ptr_eq(&first_provider, &still_same));
    assert_eq!(app.preview_snapshot.revision(), rev_before);
    assert!(app.frame_cache.lock().contains(key));

    // 2. Stage a flipped (left=0, right=255) widened ([0, 33_333]) set under a
    //    temporary set id using the real stager wire format, then copy its
    //    encoded frames into `v1` to simulate changed content + widened layout
    //    under the exact same `set_id@v1` signature.
    let tmp_set = "preview-roto-tmp";
    let begin = matte_stage_begin(
        &app,
        tmp_set.into(),
        1,
        W,
        H,
        Some("r8".into()),
        30.0,
        2,
        vec![0, 33_333],
    )
    .expect("begin temp widened set");
    let mut flipped = Vec::new();
    for _ in 0..H {
        flipped.extend_from_slice(&[0u8, 0, 255, 255]);
    }
    matte_stage_append(&app, &begin.staging_id, 0, &flipped).expect("append pts 0");
    matte_stage_append(&app, &begin.staging_id, 33_333, &flipped).expect("append pts 33333");
    let finished = matte_stage_finish(&app, &begin.staging_id).expect("finish temp set");
    let tmp_frames = PathBuf::from(&finished.dir).join("frames");

    let (project_id, project_name) = {
        let s = app.store.lock();
        (s.project.id.clone(), s.project.name.clone())
    };
    let root = crate::commands::mattes::matte_asset_root(
        &app.assets_base.lock().clone(),
        &project_id,
        &project_name,
    )
    .expect("asset root");
    let v1_dir = root.join(SET).join("v1");
    let frames_dir = v1_dir.join("frames");
    std::fs::copy(tmp_frames.join("0.matte"), frames_dir.join("0.matte"))
        .expect("overwrite 0.matte");
    std::fs::copy(
        tmp_frames.join("33333.matte"),
        frames_dir.join("33333.matte"),
    )
    .expect("write 33333.matte");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(v1_dir.join("manifest.json")).unwrap()).unwrap();
    manifest["frameCount"] = serde_json::json!(2);
    std::fs::write(
        v1_dir.join("manifest.json"),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();

    // Confirm old provider does NOT yet see timestamp 33_333.
    let t1 = MediaTime::new(33_333, 1, 1_000_000).unwrap();
    assert!(first_provider.get_matte(SET, t1).unwrap().is_none());

    // 3. Same signature, force = true -> MUST replace provider, clear matte_cache,
    //    invalidate frame_cache, see widened timestamp, and render new pixels.
    assert!(sync_preview_matte(&app, true).expect("forced sync"));
    let second_provider = app.preview_matte_provider().expect("new provider installed");
    assert!(!Arc::ptr_eq(&first_provider, &second_provider));
    assert!(app.preview_snapshot.revision() > rev_before);
    assert!(!app.frame_cache.lock().contains(key));

    let f_t1 = second_provider
        .get_matte(SET, t1)
        .expect("get widened timestamp")
        .expect("33333.matte must resolve after forced sync");
    assert_eq!(f_t1.data, flipped);

    let after = render_preview(&app, &project);
    assert_eq!(pixel(&after, 0, 0), (0, 0, 0, 255));
    assert_eq!(pixel(&after, W - 1, 0).0, 255);
}

#[test]
fn forced_sync_evicts_externally_held_arc_targets_set_only_and_reconciles_accounting() {
    use ner_mask_intel::provider_dir::directory_cache_key;
    use ner_mask_intel::{MatteFormat, MatteFrame, MatteFrameProvider, MediaTime};

    let project = project_with_matte_mask(1);
    let (_dir, app) = app_for_project(&project);

    // Stage initial v1 (left=255, right=0) and load through the preview provider.
    stage_split_set(&app, 1, 255, 0);
    assert!(sync_preview_matte(&app, false).expect("initial sync"));
    let first_provider = app.preview_matte_provider().expect("provider installed");
    let t0 = MediaTime::new(0, 1, 1_000_000).unwrap();

    // 1 & 2. Populate shared cache and retain an external Arc to SET's frame.
    let old_arc = first_provider
        .get_matte(SET, t0)
        .expect("get old")
        .expect("old frame exists");
    let old_bytes = old_arc.data.capacity();
    let old_expected_data = old_arc.data.clone();
    let cache_key = directory_cache_key(SET, 1, MatteFormat::R8Unorm, W, H);

    // Also insert an UNRELATED matte set to prove forced sync uses targeted invalidation.
    let unrelated = Arc::new(
        MatteFrame::from_r8(W, H, t0, vec![77u8; (W * H) as usize], 1.0).unwrap(),
    );
    let unrelated_bytes = unrelated.data.capacity();
    {
        let mut cache = app.matte_cache.lock().unwrap_or_else(|e| e.into_inner());
        assert!(cache.put("unrelated-set", "rel-v1", unrelated));
        assert_eq!(cache.retained_bytes(), old_bytes + unrelated_bytes);
        assert_eq!(
            cache.accounting_bytes() as usize,
            old_bytes + unrelated_bytes
        );
    }

    // 3. Overwrite v1 on disk with changed bytes (left=0, right=255) under the
    //    exact same set_id@v1 signature, then force sync.
    let tmp_set = "preview-roto-arc-tmp";
    let begin = matte_stage_begin(
        &app,
        tmp_set.into(),
        1,
        W,
        H,
        Some("r8".into()),
        30.0,
        1,
        vec![0],
    )
    .expect("begin tmp");
    let mut flipped = Vec::new();
    for _ in 0..H {
        flipped.extend_from_slice(&[0u8, 0, 255, 255]);
    }
    matte_stage_append(&app, &begin.staging_id, 0, &flipped).expect("append tmp");
    let finished = matte_stage_finish(&app, &begin.staging_id).expect("finish tmp");
    let (project_id, project_name) = {
        let s = app.store.lock();
        (s.project.id.clone(), s.project.name.clone())
    };
    let root = crate::commands::mattes::matte_asset_root(
        &app.assets_base.lock().clone(),
        &project_id,
        &project_name,
    )
    .expect("asset root");
    std::fs::copy(
        PathBuf::from(&finished.dir).join("frames/0.matte"),
        root.join(SET).join("v1/frames/0.matte"),
    )
    .expect("overwrite v1 frame");

    assert!(sync_preview_matte(&app, true).expect("forced sync"));

    // 4. Existing external Arc remains memory-safe with original bytes.
    assert_eq!(old_arc.data, old_expected_data);

    // 5. Stale entry is unreachable in cache; unrelated set stayed cached;
    //    accounting reflects ONLY cache-owned entries (`unrelated_bytes`).
    {
        let mut cache = app.matte_cache.lock().unwrap_or_else(|e| e.into_inner());
        assert!(cache.get(SET, 0, &cache_key).is_none());
        assert!(cache.get("unrelated-set", 0, "rel-v1").is_some());
        assert_eq!(cache.retained_bytes(), unrelated_bytes);
        assert_eq!(cache.accounting_bytes() as usize, unrelated_bytes);
    }

    // 6. New provider reads updated matte bytes (different Arc allocation).
    let second_provider = app.preview_matte_provider().expect("new provider");
    let new_arc = second_provider
        .get_matte(SET, t0)
        .expect("get new")
        .expect("new frame exists");
    assert!(!Arc::ptr_eq(&old_arc, &new_arc));
    assert_eq!(new_arc.data, flipped);
    let new_bytes = new_arc.data.capacity();

    // 7. Accounting equals cache-owned entries both BEFORE and AFTER releasing old_arc.
    {
        let cache = app.matte_cache.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(cache.retained_bytes(), unrelated_bytes + new_bytes);
        assert_eq!(
            cache.accounting_bytes() as usize,
            unrelated_bytes + new_bytes
        );
    }
    drop(old_arc);
    {
        let cache = app.matte_cache.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(cache.retained_bytes(), unrelated_bytes + new_bytes);
        assert_eq!(
            cache.accounting_bytes() as usize,
            unrelated_bytes + new_bytes
        );
    }
}
