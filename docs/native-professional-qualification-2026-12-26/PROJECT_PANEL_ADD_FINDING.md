# Media-bin add reports preview readiness after a failed native batch

The [mounted Project panel run](project-panel-qualified.log) adds an audio
asset through its context menu. The local, native and reopened clip IDs and
0–1,000 ms windows agree. The native batch commits.

The second add injects a transport error before the native batch for asset B.
The UI nevertheless emits `timeline-preview-ready` with B's new clip ID and
seeks to 1,000 ms. After reconciliation, local, native and reopened projects
contain only A. B's preview-ready ID does not exist in the native project.
The test uses the production panel, insertion helper and dispatch facade with
registered Tauri MockRuntime commands. It does not establish displayed pixels
or physical playback.

## First incorrect boundary

`store/upload-store.ts::addFileToTimeline` returns success after the local
mutation. Its `dispatchEditorCommands(...).then(...)` handler records native
readiness and emits the preview event without checking the result. The facade
can resolve `null` or `false` after failure and request reconciliation. The
Project panel's success toast also follows the immediate helper result.
The missing native commit is detected by the facade, but the consumer treats
the resolved promise as readiness.

## Correction specification

Separate local editability from native readiness in the returned contract.
Only publish preview-ready, seek and report committed success after an
affirmative native receipt for the current project generation. On failure,
reconcile and surface the failed add. Preserve the fast optimistic local
projection where appropriate. Test rejected and lost replies, project switch,
new-track insertion and successful retry against saved/reopened state.

Run `python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --serve --project-panel`.
