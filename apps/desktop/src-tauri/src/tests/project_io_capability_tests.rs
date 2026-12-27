//! P0-7: the project save command handler accepts only a dialog capability,
//! never a renderer-supplied path. These invoke the real `#[tauri::command]`
//! function with a genuine `tauri::State` (built via the same test-only bridge
//! used by the recovery handler tests).

use std::fs;
use std::path::PathBuf;

use tauri::Manager as _;

use crate::commands::project::{
    octavius_project_load, octavius_project_save, octavius_project_save_copy,
    octavius_project_save_current,
};
use crate::state::{ProjectIoCapabilities, ProjectIoOperation};
use crate::AppState;

/// Test-only bridge to `tauri::State` without tauri's `test` feature (a
/// dependency change). `State` is a one-field wrapper around `&AppState`.
fn state_from(state: &AppState) -> tauri::State<'_, AppState> {
    // SAFETY: single-field tuple struct around &T; identical pointer layout.
    unsafe { std::mem::transmute::<&AppState, tauri::State<'_, AppState>>(state) }
}

fn tmp_root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("octavius-project-io-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp root");
    dir
}

fn issue(app: &AppState, path: PathBuf, operation: ProjectIoOperation) -> String {
    app.project_io_caps.lock().issue(path, operation).token
}

#[test]
fn path_shaped_input_is_rejected_and_creates_nothing() {
    let root = tmp_root("path-input");
    let app = AppState::new();
    let victim = root.join("victim.octavius");
    let result = tauri::async_runtime::block_on(octavius_project_save(
        state_from(&app),
        victim.to_string_lossy().into_owned(),
    ));
    assert!(result.is_err(), "a path must never be accepted as a token");
    assert!(!victim.exists(), "no file may be written to the path string");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn wrong_operation_token_is_rejected_by_the_save_handler() {
    let root = tmp_root("wrong-op");
    let app = AppState::new();
    let target = root.join("target.octavius");
    let token = issue(&app, target.clone(), ProjectIoOperation::Load);
    let err = tauri::async_runtime::block_on(octavius_project_save(state_from(&app), token)).unwrap_err();
    assert!(err.contains("presented for save"), "{err}");
    assert!(!target.exists(), "wrong-operation use must not write");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn valid_token_writes_only_its_dialog_selected_path_and_is_single_use() {
    let root = tmp_root("valid");
    let app = AppState::new();
    let selected = root.join("selected.octavius");
    let alternative = root.join("alternative.octavius");
    let token = issue(&app, selected.clone(), ProjectIoOperation::Save);

    let saved = tauri::async_runtime::block_on(octavius_project_save(state_from(&app), token.clone()))
        .expect("dialog-issued capability must work");
    assert_eq!(saved.path, selected.to_string_lossy());
    assert!(selected.is_file(), "the dialog-selected path receives the write");
    assert!(!alternative.exists(), "no other path may be written");

    let reused = tauri::async_runtime::block_on(octavius_project_save(state_from(&app), token)).unwrap_err();
    assert!(reused.contains("already-used"), "{reused}");
    let _ = fs::remove_dir_all(&root);
}

/// P0-2 regression: a plain file save must write the user file WITHOUT
/// advancing `saved_revision`. `saved_revision` is the VCS-clean claim
/// (`is_dirty = current_revision != saved_revision`); advancing it on a
/// plain save lets a branch switch silently discard unversioned edits.
#[test]
fn plain_file_save_writes_without_claiming_vcs_clean() {
    let root = tmp_root("plain-save-dirty");
    let app = AppState::new();
    // Clean baseline, then simulate an unsaved edit (revision advances,
    // saved_revision stays behind).
    let rev_clean = app.store.lock().revision();
    app.saved_revision.store(rev_clean, std::sync::atomic::Ordering::SeqCst);
    let edited = app.store.lock().project.clone();
    app.store.lock().replace_project(edited);
    let dirty_saved = app.saved_revision.load(std::sync::atomic::Ordering::SeqCst);
    assert_ne!(app.store.lock().revision(), dirty_saved, "fixture must start dirty");

    let target = root.join("plain.octavius");
    *app.current_project_path.lock() = Some(target.clone());
    let saved = tauri::async_runtime::block_on(octavius_project_save_current(state_from(&app)))
        .expect("plain save must succeed")
        .expect("a current path yields ProjectIo");
    assert_eq!(saved.path, target.to_string_lossy());
    assert!(target.is_file(), "plain save still writes the user file");
    assert_eq!(
        app.saved_revision.load(std::sync::atomic::Ordering::SeqCst),
        dirty_saved,
        "plain save must not advance saved_revision (the VCS-clean claim)"
    );
    let _ = fs::remove_dir_all(&root);
}

/// RS-2: File Open is a load path into live state — a gate-invalid
/// project file must be refused before the store is touched, while a
/// valid legacy project loads exactly as before.
fn headless_app() -> tauri::App<tauri::Wry> {
    tauri::Builder::<tauri::Wry>::new()
        .any_thread()
        .manage(AppState::new())
        .build(tauri::test::mock_context::<tauri::Wry, _>(
            tauri::test::noop_assets(),
        ))
        .expect("headless app")
}

#[test]
fn rs2_load_rejects_gate_invalid_project_without_touching_store() {
    let root = tmp_root("rs2-load-invalid");
    let app = headless_app();
    let state = app.state::<AppState>();
    let mut invalid = octavius_core::fixtures::create_test_project("rs2-load");
    let clip = invalid
        .clips
        .get_mut("clip-video-interview-1")
        .expect("fixture clip");
    clip.display.from = 5000.0;
    clip.display.to = 0.0;
    let file = root.join("invalid.octavius");
    fs::write(
        &file,
        octavius_format::encode_project_file(&invalid).expect("encode invalid"),
    )
    .expect("write invalid file");

    let rev_before = state.store.lock().revision();
    let name_before = state.store.lock().project.name.clone();
    let token = issue(state.inner(), file, ProjectIoOperation::Load);
    let err = octavius_project_load(app.handle().clone(), app.state::<AppState>(), token)
        .expect_err("gate must reject the invalid project file");
    assert!(err.contains("NEGATIVE_CLIP_DURATION"), "gate error expected: {err}");
    assert_eq!(state.store.lock().revision(), rev_before, "store revision untouched");
    assert_eq!(state.store.lock().project.name, name_before, "store project untouched");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rs2_load_accepts_valid_legacy_project() {
    let root = tmp_root("rs2-load-ok");
    let app = headless_app();
    let state = app.state::<AppState>();
    let valid = octavius_core::fixtures::create_test_project("rs2-load-ok");
    let file = root.join("valid.octavius");
    fs::write(
        &file,
        octavius_format::encode_project_file(&valid).expect("encode valid"),
    )
    .expect("write valid file");

    let token = issue(state.inner(), file, ProjectIoOperation::Load);
    let loaded = octavius_project_load(app.handle().clone(), app.state::<AppState>(), token)
        .expect("valid legacy project must load");
    assert!(loaded.is_object());
    // Batch 4: load returns the { project, repairs } envelope.
    assert_eq!(loaded["project"]["id"], valid.id);
    assert!(loaded["repairs"].as_array().is_some_and(|r| r.is_empty()));
    assert_eq!(state.store.lock().project.id, valid.id, "store holds the loaded project");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn project_name_survives_save_as_load_rename_and_repeat_save() {
    let root = tmp_root("project-name-roundtrip");
    let app = headless_app();
    let state = app.state::<AppState>();
    let file = root.join("named-project.octavius");

    let mut project = state.store.lock().project.clone();
    project.name = "First Cut".into();
    state.store.lock().replace_project(project);
    let save_token = issue(state.inner(), file.clone(), ProjectIoOperation::Save);
    tauri::async_runtime::block_on(octavius_project_save(app.state::<AppState>(), save_token))
        .expect("Save As must write the named native project");

    let mut other = state.store.lock().project.clone();
    other.name = "Temporary".into();
    state.store.lock().replace_project(other);
    let load_token = issue(state.inner(), file.clone(), ProjectIoOperation::Load);
    octavius_project_load(app.handle().clone(), app.state::<AppState>(), load_token)
        .expect("reopen saved project");
    assert_eq!(state.store.lock().project.name, "First Cut");

    let mut renamed = state.store.lock().project.clone();
    renamed.name = "Second Cut".into();
    state.store.lock().replace_project(renamed);
    tauri::async_runtime::block_on(octavius_project_save_current(app.state::<AppState>()))
        .expect("repeat save after rename")
        .expect("loaded project has a current path");

    let mut other = state.store.lock().project.clone();
    other.name = "Temporary Again".into();
    state.store.lock().replace_project(other);
    let load_token = issue(state.inner(), file, ProjectIoOperation::Load);
    octavius_project_load(app.handle().clone(), app.state::<AppState>(), load_token)
        .expect("reopen renamed project");
    assert_eq!(state.store.lock().project.name, "Second Cut");
    let _ = fs::remove_dir_all(&root);
}

fn read_project_identity(path: &PathBuf) -> (String, String) {
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(path).expect("project file must exist"))
            .expect("project file must be valid JSON");
    // The save path writes the versioned envelope (D-29); accept a bare
    // project too so the helper reads any supported representation.
    let root = value.get("project").unwrap_or(&value);
    (
        root["id"].as_str().expect("id").to_string(),
        root["name"].as_str().expect("name").to_string(),
    )
}

fn rename_store_project(app: &AppState, name: &str) {
    let mut project = app.store.lock().project.clone();
    project.name = name.into();
    app.store.lock().replace_project(project);
}

/// NAV-01 critical scenario: open A → Save a Copy as B → edit A → ordinary
/// Save still targets A; B stays an independent snapshot of the copy-time
/// contents. Identity (project id) is intentionally preserved — assets key
/// off it; independence is the working path, not a minted id.
#[test]
fn save_copy_keeps_working_path_and_later_save_targets_original_nav01() {
    let root = tmp_root("save-copy-scenario");
    let app = AppState::new();
    let path_a = root.join("project-a.octavius");
    let path_b = root.join("project-b.octavius");

    rename_store_project(&app, "Project A");
    let project_id = app.store.lock().project.id.clone();

    // Save As A: A becomes the working path.
    let token_a = issue(&app, path_a.clone(), ProjectIoOperation::Save);
    tauri::async_runtime::block_on(octavius_project_save(state_from(&app), token_a))
        .expect("Save As A");
    assert_eq!(*app.current_project_path.lock(), Some(path_a.clone()));

    // Simulate unsaved-edit recovery state, then edit and Save a Copy to B.
    *app.recovery_first_dirty.lock() = Some(std::time::Instant::now());
    rename_store_project(&app, "Project A edited");
    let token_copy = issue(&app, path_b.clone(), ProjectIoOperation::SaveCopy);
    let copied = tauri::async_runtime::block_on(octavius_project_save_copy(
        state_from(&app),
        token_copy,
    ))
    .expect("Save a Copy must write B");
    assert_eq!(copied.path, path_b.to_string_lossy());
    assert_eq!(
        *app.current_project_path.lock(),
        Some(path_a.clone()),
        "copy must not repoint the working path"
    );
    assert!(
        app.recovery_first_dirty.lock().is_some(),
        "copy must not clear the original's recovery-dirty marker"
    );

    // Continue editing A; ordinary Save must update A only.
    rename_store_project(&app, "Project A final");
    tauri::async_runtime::block_on(octavius_project_save_current(state_from(&app)))
        .expect("ordinary save")
        .expect("current path present");

    assert_eq!(
        read_project_identity(&path_a),
        (project_id.clone(), "Project A final".into())
    );
    assert_eq!(
        read_project_identity(&path_b),
        (project_id, "Project A edited".into()),
        "B remains the independent copy-time snapshot"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn save_copy_wrong_operation_and_bogus_tokens_fail_closed_nav01() {
    let root = tmp_root("save-copy-wrong-op");
    let app = AppState::new();
    let path_a = root.join("project-a.octavius");
    let path_b = root.join("project-b.octavius");
    *app.current_project_path.lock() = Some(path_a.clone());

    let copy_token = issue(&app, path_b.clone(), ProjectIoOperation::SaveCopy);
    let err = tauri::async_runtime::block_on(octavius_project_save(
        state_from(&app),
        copy_token,
    ))
    .unwrap_err();
    assert!(err.contains("presented for save"), "{err}");
    assert!(!path_b.exists());

    let save_token = issue(&app, path_b.clone(), ProjectIoOperation::Save);
    let err = tauri::async_runtime::block_on(octavius_project_save_copy(
        state_from(&app),
        save_token,
    ))
    .unwrap_err();
    assert!(err.contains("presented for saveCopy"), "{err}");
    assert!(!path_b.exists());

    let err = tauri::async_runtime::block_on(octavius_project_save_copy(
        state_from(&app),
        "bogus-token".into(),
    ))
    .unwrap_err();
    assert!(err.contains("invalid or already-used"), "{err}");
    assert_eq!(*app.current_project_path.lock(), Some(path_a));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn save_copy_overwrites_existing_destination_nav01() {
    let root = tmp_root("save-copy-overwrite");
    let app = AppState::new();
    let path_b = root.join("existing.octavius");
    fs::write(&path_b, b"stale junk").expect("seed destination");
    rename_store_project(&app, "Copy Contents");

    let token = issue(&app, path_b.clone(), ProjectIoOperation::SaveCopy);
    tauri::async_runtime::block_on(octavius_project_save_copy(state_from(&app), token))
        .expect("copy over existing destination");
    let (_, name) = read_project_identity(&path_b);
    assert_eq!(name, "Copy Contents");
    assert!(
        app.current_project_path.lock().is_none(),
        "copy onto a fresh app must not invent a working path"
    );
    assert_eq!(
        ProjectIoOperation::from_command("saveCopy"),
        Ok(ProjectIoOperation::SaveCopy)
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn capability_token_contains_no_path_material() {
    let mut caps = ProjectIoCapabilities::new();
    let response = caps.issue(
        PathBuf::from("C:\\users\\private\\secret.octavius"),
        ProjectIoOperation::Save,
    );
    assert!(!response.token.contains("private"), "token must be opaque");
    assert!(!response.token.contains("secret"), "token must be opaque");
    assert_eq!(response.display, "secret.octavius");
}


#[test]
fn project_replacement_invalidates_dialog_save_tokens() {
    let app = headless_app();
    let state = app.state::<AppState>();
    let target = std::env::temp_dir().join(format!("octavius-stale-save-{}.octavius", uuid::Uuid::new_v4()));
    let token = issue(state.inner(), target.clone(), ProjectIoOperation::Save);
    let project = state.store.lock().project.clone();
    let payload = serde_json::to_value(project).unwrap();
    crate::commands::project::octavius_project_hydrate(
        app.handle().clone(), app.state::<AppState>(), payload
    ).expect("same-ID hydrate");
    let result = tauri::async_runtime::block_on(octavius_project_save(app.state::<AppState>(), token));
    assert!(result.is_err(), "old dialog must not authorize a new project");
    assert!(!target.exists());
    assert!(state.current_project_path.lock().is_none());
}
