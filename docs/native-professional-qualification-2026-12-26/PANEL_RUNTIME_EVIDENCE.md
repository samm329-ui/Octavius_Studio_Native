# Transition panel interaction evidence

## Scope

An isolated headless Edge instance mounted the actual `TransitionEditView`,
its shared controls and command factory. The harness replaced the engine
provider with a test adapter that sends the command JSON over loopback to
the current-source Rust Store. The bridge calls the real dispatch, scene
evaluation, save and load operations. The test reads the React-rendered
evidence element after each response. It uses browser input events for
the numeric field and pointer events for the buttons and popover.

The test bypasses the production React provider, Tauri IPC, desktop window
and presentation surface. It verifies the mounted component and native
state under the test adapter. It does not establish physical display output,
Tauri event delivery, undo grouping or the complete panel's coverage.

The `-Facade` variant also mounts the actual TypeScript EngineStore and
uses the production dispatch facade, command mailbox and native content
router. Its injected invoke function connects to the test bridge, which
calls the real `Store::dispatch_fenced`. The
[fenced trace](panel-facade-fenced.log) records committed receipts and
successive revisions 1–4. The native desktop command wrapper, its error
mapping and event publication remain outside the harness. The fixture
selects native-authority mode explicitly.

## Results

| Control | Native and reopened result | Evaluated output |
| --- | --- | --- |
| Duration | 1000 to 500 ms, applied and reopened as 500 | At 1875 ms, outgoing/incoming opacity changes from 0.625/0.375 to 0.75/0.25 |
| Cut alignment | center to start, applied and reopened as start | At 2250 ms, both opacities are 0.5 |
| Reverse direction | false to true, applied and reopened as true | Cross-dissolve midpoint stays 0.5/0.5. Spatial direction needs a directional transition fixture |
| Easing | linear to ease-in, applied and reopened as ease-in | At 2250 ms, incoming opacity changes from 0.5 to 0.25 |

The timestamp, project and clip identities are held fixed within each
comparison. The evidence captures evaluated opacity and persisted values.
The [dissolve composition finding](CPU_DISSOLVE_COMPOSITION.md) separately
shows why correct evaluated values do not establish correct pixels.

## Path and reproduction

- `transition-panel.tsx` contains the duration, alignment, reverse and easing
  handlers. They dispatch `updateTransition` through the provider hook.
- The harness bundles that component with an in-memory export, retaining
  the application command factory and UI primitives.
- `panel-native-bridge.rs` deserializes the command, invokes
  `Store::dispatch`, evaluates at 1875 and 2250 ms, then saves and reloads
  the project. Its response supplies the displayed evidence.
- `run-panel-harness.ps1` compiles the bridge and runs the isolated test.
  It expects the current-source debug libraries described in
  [current-source build evidence](CURRENT_SOURCE_BUILD.md), Node, Rust,
  GStreamer and the specified Edge executable. Library hashes and paths
  may need updating after a rebuild. It uses a temporary profile and
  cleans up only its own process tree and temporary directory.
- Run `run-panel-harness.ps1 -Facade` to include the production facade and
  router with the test invoke transport and fenced native dispatch.
- [Recorded output](panel-harness.log) contains each observed result.

The production Tauri IPC acknowledgement and event path still need
independent integration qualification. Advanced controls, removal,
selection, slider drag and all other panels remain outside this test.
