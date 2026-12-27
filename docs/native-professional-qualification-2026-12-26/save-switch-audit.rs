// Included in the disposable shadow copy of commands/project.rs only.
#[test]
fn save_completion_after_switch() {
    use super::*;
    use std::{sync::Arc, time::{Duration, Instant}};
    let dir = std::env::temp_dir().join(format!("octavius-save-switch-audit-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let a = dir.join("a.octavius");
    let b = dir.join("b.octavius");
    let state = Arc::new(AppState::new());
    {
        let mut store = state.store.lock();
        store.project.name = "Project A".into();
    }
    // Hold only the completion-path lock. File I/O and the project snapshot
    // proceed through the production save function without an injected delay.
    let mut current = state.current_project_path.lock();
    *current = Some(a.clone());
    let worker_state = state.clone();
    let worker_path = a.clone();
    let worker = std::thread::spawn(move || tauri::async_runtime::block_on(
        save_project_to_path_async(&worker_state, worker_path, true)));
    let deadline = Instant::now() + Duration::from_secs(30);
    while !a.exists() && Instant::now() < deadline { std::thread::sleep(Duration::from_millis(10)); }
    assert!(a.exists(), "save A did not publish its file");
    let next = octavius_core::model::create_empty_project("Project B");
    persistence_ops::save_project_to_file(&next, &b).unwrap();
    state.store.lock().replace_project(next);
    *current = Some(b.clone());
    drop(current);
    worker.join().unwrap().unwrap();
    let observed = state.current_project_path.lock().clone().unwrap();
    assert_eq!(observed, a, "expected stale save to install A's path");
    let before = persistence_ops::load_project_only(&a).unwrap();
    assert_eq!(before.name, "Project A");
    tauri::async_runtime::block_on(save_project_to_path_async(&state, observed, true)).unwrap();
    let after = persistence_ops::load_project_only(&a).unwrap();
    let untouched = persistence_ops::load_project_only(&b).unwrap();
    assert_eq!(after.name, "Project B");
    assert_eq!(untouched.name, "Project B");
    println!("save A completed after switch: current_path={} A_before={} A_after={} B={}",
        a.display(), before.name, after.name, untouched.name);
    let resolved = dir.canonicalize().unwrap();
    assert_eq!(resolved.parent().unwrap(), std::env::temp_dir().canonicalize().unwrap());
    assert_eq!(resolved.file_name().unwrap(), format!("octavius-save-switch-audit-{}", std::process::id()).as_str());
    std::fs::remove_file(a).unwrap();
    std::fs::remove_file(b).unwrap();
    std::fs::remove_dir(resolved).unwrap();
}
