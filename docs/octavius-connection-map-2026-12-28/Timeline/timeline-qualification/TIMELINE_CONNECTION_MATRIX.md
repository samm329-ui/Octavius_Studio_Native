# Connection inventory

For the detailed command, event, ownership and failure routes, see the [integration reference](TIMELINE_INTEGRATION_REFERENCE.md). The [component inventory](TIMELINE_COMPONENT_INVENTORY.md) and [operation paths](TIMELINE_OPERATION_PATHS.md) identify the source modules behind each connection.

The entries below describe architectural relationships. Their runtime qualification remains open unless the evidence ledger explicitly identifies a tested path. A relationship may use shared project state rather than a direct IPC call.

| ID | Surface | Direction and transport | Ownership and payload | Recovery / evidence |
|---|---|---|---|---|
| C01 | Program Monitor | Timeline → native project/transport → preview | Project revision, playhead | Revision refresh and seek ownership; desktop unverified |
| C02 | Source Monitor | Source → Timeline via insert planning and batch | Source range, asset, target tracks | Owned edit snapshot; native integration unverified |
| C03 | Project Media | Media drag → Timeline drop | Asset identity and destination | Drop validation; rollback unverified |
| C04 | Effect Controls | Shared selection and project commands | Clip IDs and effect parameters | Dispatch reconciliation; runtime unverified |
| C05 | Transitions | Timeline ↔ project transition state | Clip IDs, duration and easing | Projection commit; GUI unverified |
| C06 | Keyframes | Shared project state ↔ editor | Clip-local tracks and keys | Split planner; numeric tests only |
| C07 | Text Properties | Shared project state | Text clip properties | Protected subsystem; integration unverified |
| C08 | Subtitles | Shared project state | Subtitle clip placement | Protected subsystem; integration unverified |
| C09 | Markers | Timeline ↔ marker layer | Marker time, ID and selection | Project dispatch; runtime unverified |
| C10 | Audio Workspace | Timeline ↔ audio selection and parameters | Clip-local ranges, session token | Frontend callback ownership tests passed; device output remains open |
| C11 | Audio Lab | Timeline context → audio tools | Selected clip identity | Job ownership unverified |
| C12 | Rotoscope | Timeline context → panel | Selected clip, panel state | Job ownership unverified |
| C13 | Video Scopes | Preview/project → scopes | Frame or composition data | Runtime unverified |
| C14 | Export Workspace | Project → export | Project snapshot and output settings | Export parity unverified |
| C15 | Captions | Timeline header ↔ caption job | Job ID, project generation, clips | Cancellation and ownership require runtime check |
| C16 | Preview cache | Project change → invalidation | Revision and changed slices | Native refresh; presentation unverified |

For content edits, the [content router](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts) carries transaction IDs and revision fences through the [mailbox](../../apps/editor-ui/src/features/editor/bridge/command-mailbox.ts). The native [batch boundary](../../rust/engine/crates/octavius-app/src/dispatch_fenced.rs) rolls back declined batches. The [revision mirror](../../apps/editor-ui/src/features/editor/bridge/native-revision-mirror.ts) consumes project-change events. Per-surface runtime payload and cancellation coverage remains incomplete.
