# Operation register

The [operation paths](TIMELINE_OPERATION_PATHS.md) expand this summary into individual workflows, including source modules, command routes and expected outcomes.

| Operation | Execution and ownership | Evidence status |
|---|---|---|
| Select / multi-select | Local linked selection, routed selection state | Source inspected |
| Track Select Forward | Native query or local fallback; stale results discarded on selection or project change | Source change, GUI open |
| Move / linked move | Local draft, fenced move and overwrite batch | Focused tests |
| Trim / ripple trim | Local frame and source mapping, fenced commit | Focused lifecycle tests |
| Split | Reducer partitions geometry and keyframes. Interactive razor, playhead and toolbar preflight each linked clip's animation and explain unsupported splits. | Numeric sampling and color rejection tested; native and other entry points need more coverage |
| Overwrite | Planner resolves affected neighbors; locked linked group rejects | Focused TS and Rust test |
| Ripple delete | Planner previews scope; native confirmation before success feedback | Planner tests, UI open |
| Snap | Local magnetic and collision policy | Existing tests; performance open |
| Transition resize | Local duration draft, one commit | Lifecycle contract test |
| Source insert / overwrite | Source range and destination planned into owned batch | Native qualification open |
| Media drop | Destination resolver and track creation | Rollback qualification open |
| Track changes | Track commands through dispatch | Runtime open |
| Play / pause / seek / step | Native transport and audio drivers, tick events | Desktop open |
| Audio controls | Coalesced session parameter updates carry the captured token; callbacks check sequence, epoch and project generation | Frontend race tests passed; native device output open |
| Waveform / spectrogram | Peak or audio data fetch, local drawing / FFT | Resource measurements open |
| Copy / cut / paste | Clipboard and project commands | Failure recovery open |
| Attribute operations | Project commands on selected clips | Native feedback open |
| Undo / redo | Native history under native authority | Complex integration open |

The main UI entry is [timeline.tsx](../../apps/editor-ui/src/features/editor/timeline/timeline.tsx). The register is a working inventory; individual GUI and native outcomes require separate evidence.
