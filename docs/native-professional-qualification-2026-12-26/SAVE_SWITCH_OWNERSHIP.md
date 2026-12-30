# Save completion across project replacement

**Defective** `apps/desktop/src-tauri/src/commands/project.rs:169-204` clones a project and revision, awaits a blocking file write, then sets `current_project_path`, clears recovery dirty state, and marks a recovery session clean when `retain_as_current` is true. It does not check whether the captured project is still current. The load path at lines 218-259 replaces the Store and sets the loaded path separately.

The source permits this ordering. Save A starts and waits for disk I/O. Load B replaces the project and sets B's path. Save A completes and installs A's path as the current path. A subsequent save-current can then write B to A's path. The old snapshot written by the first save is valid, while the completion changes ownership of the live session.

## Native reproduction

The [native test](save-switch-audit.rs) runs the production asynchronous save
function against disposable files. It holds the current-path mutex until A's
file is published, replaces the Store project and path with B, then releases
the mutex. The [observed result](save-switch-native.log) shows A's path
reinstalled. A subsequent call to the same save function writes Project B to
the A file. The separate B file remains B.

The test uses a controlled Store replacement and the production save function.
It does not invoke the full file-open command or establish that a particular
desktop interaction reaches this ordering. Recovery-session and VCS state were
not populated in the test. No user project files were used.

Run `python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --save-switch`.

**Recommendation** Capture the Store epoch or project generation alongside the snapshot. After I/O, update current-path and recovery state only when the same project generation is still current. Preserve the completed save result for A without attaching it to B. Serialize competing save-as operations or fence them by operation identity. Use the saved revision to determine whether edits made during the save remain dirty.

Test delayed save A followed by load B, new-project creation and another save. Use disposable files with distinct contents. Check paths, recovery ownership and dirty state after each completion. Include a save of the same project while edits continue and two save-as operations finishing in reverse order.
