# AI native execution qualification

## Scope and evidence

The 29 failures previously reported in the agent harness and AI parity files were reproduced against their original frontend-only fixtures. The affected tests now seed the production Rust Store through the command router, await projection reconciliation, and check committed state. The two files and the additional native execution tests passed 53/53 with the Store probe enabled. The probe uses JSON-lines IPC in place of Tauri and does not exercise a WebView or physical devices.

## Production defect

Marker navigation inside an agent task sent SET_PLAYHEAD through the scoped content-batch path. Rust rejects transport commands in that batch, causing the agent envelope to report a failed operation after the local seek. The facade now sends presentation commands through the ordinary fenced path. The native marker test verifies the seek and the agent result.

## Fixture corrections

The old tests assigned engineStore.state directly and expected committed content from a TypeScript-only environment. The replacement fixture starts an isolated Rust Store, seeds tracks, clips and markers with commands, and waits for native projection reconciliation. Agent scopes are closed before each Store is disposed. The undo test checks the native project as well as the projected state. Font, rendering and desktop qualification remain separate.

## Previously failing cases

Each case below passed in the focused native-backed run. This establishes the behavior exercised by that case, subject to the probe boundary above.

| File | Case |
| --- | --- |
| agent-harness.test.ts | apply_audio_effect applies compressor to an audio clip with defaults |
| agent-harness.test.ts | apply_effect (dual registry) accepts an audio kind directly |
| agent-harness.test.ts | set_audio_fades writes fadeInMs/fadeOutMs and validates duration |
| agent-harness.test.ts | duck_audio_under_clips keys music volume under speech |
| agent-harness.test.ts | mask add/update/remove round-trip with percent geometry |
| agent-harness.test.ts | set_blend_mode persists details.blendMode |
| agent-harness.test.ts | set_global_grading writes project-wide state and toggle_effect works generically |
| agent-harness.test.ts | set_speed_ramp creates a timeRemap hold track with normalized coverage |
| agent-harness.test.ts | set_speed_ramp smooth mode uses linear interpolation |
| agent-harness.test.ts | set_keyframe accepts timeRemap and reports it via list_keyframable_properties |
| agent-harness.test.ts | set_keyframe handles effect params with kind reference + enum hold coercion |
| agent-harness.test.ts | set_rgb_curve writes sorted points into lumetri curves |
| agent-harness.test.ts | set_vignette + set_hsl_secondary + module reset |
| agent-harness.test.ts | apply_text_animation writes animations + tuning, clears cleanly |
| agent-harness.test.ts | agent task envelope: one run of tool calls = one undoable task + task undo |
| ai-parity-regression.test.ts | REGRESSION: /track audio via slash path creates A2 (not V1) |
| ai-parity-regression.test.ts | REGRESSION: /track video via slash path creates V2 (not another V1) |
| ai-parity-regression.test.ts | REGRESSION: bare /track defaults to video V2 |
| ai-parity-regression.test.ts | REGRESSION: add_track chat path V1 -> V2 with correct per-group order |
| ai-parity-regression.test.ts | REGRESSION: add_track with explicit custom name still gets a free order |
| ai-parity-regression.test.ts | REGRESSION: second add_track never duplicates a name (V2 then V3) |
| ai-parity-regression.test.ts | insert_track below V1 lands adjacent and renumbers auto names |
| ai-parity-regression.test.ts | insert_track preserves custom-named tracks |
| ai-parity-regression.test.ts | volume 1.5 (0-2 convention) clamps to the engine max of 100 percent |
| ai-parity-regression.test.ts | opacity 50 (percent convention) is stored as 0.5 (engine 0-1) |
| ai-parity-regression.test.ts | opacity 0.5 (0-1 convention) is stored as 0.5 |
| ai-parity-regression.test.ts | update_marker changes time and label |
| ai-parity-regression.test.ts | set_keyframe writes a keyframe track and verifies |
| ai-parity-regression.test.ts | set_keyframe at the playhead defaults to clip-local time |

## Remaining qualification

Other frontend failures and desktop runtime acceptance remain open. Run with OCTAVIUS_STORE_PROBE pointing to the built editor_bridge_probe executable. Without that variable the native AI cases are skipped.
