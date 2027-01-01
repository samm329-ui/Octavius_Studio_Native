# Frontend regression failures

This inventory records the final full Node run with the native store probe configured. Each entry remains open until reproduced and classified against the native runtime or corrected. The earlier caption-client and cue-metadata expectation failures were corrected before this run.

## `tests\agent-harness.test.ts` (14)

- apply_audio_effect applies compressor to an audio clip with defaults — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- set_audio_fades writes fadeInMs/fadeOutMs and validates duration — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- duck_audio_under_clips keys music volume under speech — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- mask add/update/remove round-trip with percent geometry — TypeError: Cannot read properties of undefined (reading 'masks')
- set_blend_mode persists details.blendMode — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- set_global_grading writes project-wide state and toggle_effect works generically — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- set_speed_ramp creates a timeRemap hold track with normalized coverage — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- set_speed_ramp smooth mode uses linear interpolation — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- set_keyframe accepts timeRemap and reports it via list_keyframable_properties — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- set_keyframe handles effect params with kind reference + enum hold coercion — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- set_rgb_curve writes sorted points into lumetri curves — AssertionError [ERR_ASSERTION]: Failed to create grading effect.
- set_vignette + set_hsl_secondary + module reset — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- apply_text_animation writes animations + tuning, clears cleanly — TypeError: Cannot read properties of undefined (reading 'in')
- agent task envelope: one run of tool calls = one undoable task + task undo — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:

## `tests\agent-x-resume.test.ts` (1)

- a needsInput tool registers a pending task on the live run — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:

## `tests\ai-control.test.ts` (2)

- duplicate_clip creates a new clip — AssertionError [ERR_ASSERTION]: The expression evaluated to a falsy value:
- clear_markers removes all markers — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:

## `tests\ai-new-tools.test.ts` (7)

- add_track / delete_track / reorder_track — AssertionError [ERR_ASSERTION]: The expression evaluated to a falsy value:
- add_caption auto-creates subtitle track and stores text — TypeError: Cannot read properties of undefined (reading 'type')
- update_caption merges styling without clobbering text — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- ripple_delete closes the gap — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- merge_clips then unmerge_clip — AssertionError [ERR_ASSERTION]: a merged clip should exist
- toggle_clip_enabled / set_clip_label / rename_clip — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- update_effect updates an applied effect's params — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:

## `tests\ai-parity-regression.test.ts` (14)

- REGRESSION: /track audio via slash path creates A2 (not V1) — TypeError: Cannot read properties of undefined (reading 'name')
- REGRESSION: /track video via slash path creates V2 (not another V1) — TypeError: Cannot read properties of undefined (reading 'name')
- REGRESSION: bare /track defaults to video V2 — TypeError: Cannot read properties of undefined (reading 'name')
- REGRESSION: add_track chat path V1 -> V2 with correct per-group order — TypeError: Cannot read properties of undefined (reading 'name')
- REGRESSION: add_track with explicit custom name still gets a free order — TypeError: Cannot read properties of undefined (reading 'name')
- REGRESSION: second add_track never duplicates a name (V2 then V3) — AssertionError [ERR_ASSERTION]: Expected values to be strictly deep-equal:
- insert_track below V1 lands adjacent and renumbers auto names — TypeError: Cannot read properties of undefined (reading 'order')
- insert_track preserves custom-named tracks — AssertionError [ERR_ASSERTION]: custom name must survive renumbering
- volume 1.5 (0-2 convention) clamps to the engine max of 100 percent — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- opacity 50 (percent convention) is stored as 0.5 (engine 0-1) — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- opacity 0.5 (0-1 convention) is stored as 0.5 — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- update_marker changes time and label — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- set_keyframe writes a keyframe track and verifies — AssertionError [ERR_ASSERTION]: {"ok":false,"result":{"ok":false,"verified":false,"clipId":"c1","property":"scale","keyframe":{"time":1000,"value":130,"interpolation":"linear"}},"error":"Tool reported failure without a message.","needsApproval":false}
- set_keyframe at the playhead defaults to clip-local time — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:

## `tests\audio-effect-apply-chain.test.ts` (3)

- standalone audio selection: apply targets the audio clip, store records it, panel read finds it — AssertionError [ERR_ASSERTION]: pickApplyTargetClip returns the audio clip id
- linked [video, audio] selection: apply still targets audio, video clip stays clean — AssertionError [ERR_ASSERTION]: audio preferred over first-selected video
- UPDATE_EFFECT on the audio clip mutates the same params the compiler reads — TypeError: Cannot read properties of undefined (reading 'appliedEffects')

## `tests\audio-effect-chain-guard.test.ts` (3)

- APPLY_EFFECT accepts a production chainable audio kind — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- LOAD_PROJECT quarantines unsupported effect kinds but keeps them for recovery — AssertionError [ERR_ASSERTION]: unknown kind quarantined
- quick adjustment aliases survive hydration and subsequent effect edits — AssertionError [ERR_ASSERTION]: Expected values to be strictly deep-equal:

## `tests\audio-range-effects.test.ts` (2)

- setClipRangeEffects: full replacement, never merged — AssertionError [ERR_ASSERTION]: Expected values to be strictly deep-equal:
- setClipRangeEffects: serialization survives a save/reopen simulation — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:

## `tests\clear-all-root-sequence.test.ts` (2)

- CLEAR_ALL keeps the root sequence and the project stays configurable — AssertionError [ERR_ASSERTION]: tracks are cleared
- CLEAR_ALL preserves the existing sequence settings — AssertionError [ERR_ASSERTION]: canvas survives a timeline clear

## `tests\color-matte-drop.test.ts` (2)

- Color Matte color survives drag preparation, clip placement, save and reload — TypeError: timelineElement.getBoundingClientRect is not a function
- Color Matte accepts nested color and rejects missing or malformed colors — TypeError: timelineElement.getBoundingClientRect is not a function

## `tests\command-parity-boundaries.test.ts` (7)

- F6 SPLIT: an OUT transition follows the right piece — AssertionError [ERR_ASSERTION]: clip split into two pieces
- F6 SPLIT: an IN transition follows the left piece — TypeError: Cannot read properties of undefined (reading 'id')
- F6 MERGE: outer transitions move to the compound, the internal cut is dropped — AssertionError [ERR_ASSERTION]: a compound clip exists
- F6 MERGE: both keyframe bags fold into the compound with the second shifted — TypeError: Cannot read properties of undefined (reading 'id')
- F6 UNMERGE: the compound bag is partitioned back to the children — TypeError: Cannot read properties of undefined (reading 'id')
- F6 UNMERGE: a keyframe exactly on a boundary lands in the earlier child — TypeError: Cannot read properties of undefined (reading 'id')
- F6 UNMERGE: outer transitions return to the first and last child — TypeError: Cannot read properties of undefined (reading 'id')

## `tests\command-parity-project-scope.test.ts` (3)

- F6: CLEAR_ALL drops keyframe tracks so no keyframe outlives its clip — AssertionError [ERR_ASSERTION]: precondition: keyframes exist
- F6: CLEAR_ALL drops the live timeline marker array — AssertionError [ERR_ASSERTION]: precondition: marker exists
- F6: REMOVE_TRACK drops transitions whose endpoints were deleted — AssertionError [ERR_ASSERTION]: REMOVE_TRACK must cascade transitions (native: cascade_transitions_delete)

## `tests\effect-nested-lumetri-path.test.ts` (3)

- the Rust command writes the nested branch into the engine state — TypeError: Cannot read properties of undefined (reading 'appliedEffects')
- the engine's effect update also writes the nested branch — TypeError: Cannot read properties of undefined (reading 'appliedEffects')
- a keyframe resolves the nested value at the clip-local time — AssertionError [ERR_ASSERTION]: the clip's display.from offset must be subtracted

## `tests\engine-store-subscription.test.ts` (1)

- F11: unsubscribing one of two identical subscriptions keeps the other live — AssertionError [ERR_ASSERTION]: the listener runs once per change, not once per registration

## `tests\engine-upload.test.ts` (7)

- ADD_UPLOAD: adds upload to state — AssertionError [ERR_ASSERTION]: upload should be present
- ADD_UPLOAD: preserves new additive fields — AssertionError [ERR_ASSERTION]: upload should be present
- UPDATE_UPLOAD: patches upload fields — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- UPDATE_UPLOAD: patches objectUrl — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- UPDATE_UPLOAD: patches multiple fields at once — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- UPDATE_UPLOAD: does not affect other uploads — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- ADD_MEDIA_ASSET: preserves new additive fields — AssertionError [ERR_ASSERTION]: media asset should be present

## `tests\font-contract.test.ts` (2)

- emits the canonical triple and strips UI metadata — AssertionError [ERR_ASSERTION]: Roboto-Regular not staged
- round-trips: migrate -> dispatch -> save -> reload -> same usable fonts — AssertionError [ERR_ASSERTION]: Expected values to be strictly deep-equal:

## `tests\keyframe-discovery.test.ts` (2)

- discovery resolves effect param names through the effect catalogue — AssertionError [ERR_ASSERTION]: display name resolved via catalogue (with the adopted [Rust] badge)
- discovery marks discrete domains for toggle/select controls — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:

## `tests\keyframe-removal-batching.test.ts` (1)

- K4: an effect's N keyframe tracks are removed with one history entry — TypeError: Cannot read properties of undefined (reading 'length')

## `tests\media-project-reconciliation.test.ts` (2)

- reconcileProjectMedia: a row outside the project is adopted and its clip re-pointed — AssertionError [ERR_ASSERTION]: the external file must be handed to the shell for adoption
- reconcileProjectMedia: a row that cannot be adopted is reported, never deleted — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:

## `tests\media-relink-f09.test.ts` (6)

- F-09 findMissingUploads flags only unresolvable stored paths — AssertionError [ERR_ASSERTION]: Expected values to be strictly deep-equal:
- F-09 relink publishes one batch and preserves asset identity — AssertionError [ERR_ASSERTION]: {"ok":false,"reason":"upload-not-found","relinkedClips":0,"skipped":[]}
- F-09 rejection leaves row, asset and clip intact and permits retry — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- F-09 distinct assets sharing a path are never repointed together — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- F-09 probe failure and stale preparation never submit — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- F-09 unknown receipt is reported without retrying — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:

## `tests\media-workflow.test.ts` (3)

- M3: a confirmed acquisition lands in the Agent Browser folder — AssertionError [ERR_ASSERTION]: the acquired clip must be grouped, not left at the library root
- M4: place mirrors once, delegates to the existing path, verifies — AssertionError [ERR_ASSERTION]: {"ok":false,"error":"Media asset not found."}
- M5: mixed-outcome chain — import, skip-next, human pause, resume, library, timeline — AssertionError [ERR_ASSERTION]: {"ok":false,"error":"Media asset not found."}

## `tests\native-audio-authority-contract.test.ts` (3)

- a true second source (blob + nativePath) is still double coverage — AssertionError [ERR_ASSERTION]: a web-playable src next to a native path is diagnostic metadata
- web metadata on one clip cannot silence native playback for the timeline — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- objectUrl/previewUrl next to a native path are still double coverage — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:

## `tests\native-audio-lab-contract.test.ts` (1)

- wire keys match the Rust command signatures (fx_state -> fxState) — AssertionError [ERR_ASSERTION]: Expected values to be strictly deep-equal:

## `tests\native-batch-contract.test.ts` (1)

- menu-bar onPaste wraps its ADD_CLIP loop in a native batch — AssertionError [ERR_ASSERTION]: menu-bar onPaste must open/close a native batch around its ADD_CLIP loop

## `tests\native-command-snapshot.test.ts` (1)

- D16: batchCommands snapshots at call time too — Error: Unmatched batch receipt

## `tests\native-keyframe-mask-contract.test.ts` (2)

- keyframe store per-op functions mirror natively (no silent local-only edits) — AssertionError [ERR_ASSERTION]: use-keyframe-store must mirror per-key edits natively (keyframeAdd()
- K1: per-key mirrors pair with a local-only whole-track leg — AssertionError [ERR_ASSERTION]: five per-key ops plus the rollback re-sync keep the local-only leg

## `tests\native-mask-segment-contract.test.ts` (1)

- intelligent mask controls invoke native segmentation with normalized point prompts — AssertionError [ERR_ASSERTION]: prompts must be canvas-normalized point coordinates carrying polarity

## `tests\native-persistence-contract.test.ts` (1)

- Open hydrates locally via LOAD_PROJECT (Rust rejects LoadProject by design) — AssertionError [ERR_ASSERTION]: the hydrate helper must replace the local project via LOAD_PROJECT

## `tests\native-preview-contract.test.ts` (18)

- the surface subscribes to the exact event name the shell emits — AssertionError [ERR_ASSERTION]: no plugin:event|listen call; saw []
- the listen payload uses EventTarget::Any and a bare callback id — AssertionError [ERR_ASSERTION]: no plugin:event|listen call; saw []
- a streamed frame reaches subscribers synchronously, with no polling — AssertionError [ERR_ASSERTION]: delivery is synchronous — no tick, no timer
- subscribing after a frame has arrived still fires immediately — AssertionError [ERR_ASSERTION]: a mid-playback subscriber must not be left blank
- a listener may unsubscribe itself during delivery — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- installNativePreview is idempotent — AssertionError [ERR_ASSERTION]: one subscription, not three
- uninstallNativePreview unlistens and clears the mirror — AssertionError [ERR_ASSERTION]: no plugin:event|listen call; saw []
- disposing before listen resolves still releases the Rust-side listener — AssertionError [ERR_ASSERTION]: the late-resolving listen must still be released
- the install handle performs the FULL teardown, not just the Rust unlisten — AssertionError [ERR_ASSERTION]: precondition: a frame is mirrored
- a torn-down surface can be re-installed and streams again — AssertionError [ERR_ASSERTION]: the second lifetime must receive frames
- a scrub frame and a stream frame share one slot — newest write wins — AssertionError [ERR_ASSERTION]: precondition: the stream frame landed
- a stream frame's revision narrows into the mirror with its pixels — AssertionError [ERR_ASSERTION]: the stream-path revision travels with the pixels it describes
- production handoff: a late paused response cannot overwrite a newer live frame — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- a failed live subscription is reported and can be retried without reinstalling — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- the surface never serializes the project — AssertionError [ERR_ASSERTION]: the transport import must stay type-only so it adds no runtime edge
- closing the gate drops the stored pixels atomically — AssertionError [ERR_ASSERTION]: precondition: pixels stored
- clear drops pixels and notifies change subscribers — AssertionError [ERR_ASSERTION]: precondition: pixels stored
- publish notifies change subscribers (the overlay's re-render path) — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:

## `tests\native-preview-surface-contract.test.ts` (1)

- DOM overlays are withheld while a native HWND owns the pixels — AssertionError [ERR_ASSERTION]: PreviewDrawingOverlay is outside the native-active gate

## `tests\null-envelope-contract.test.ts` (1)

- G1: split temporaryIds reconcile via TransactionReceipt and preserve downstream references — AssertionError [ERR_ASSERTION]: The expression evaluated to a falsy value:

## `tests\project-switch-barrier.test.ts` (1)

- dispatches are refused while a project switch is in progress and resume after — AssertionError [ERR_ASSERTION]: Expected values to be strictly deep-equal:

## `tests\source-monitor-store.test.ts` (1)

- openSource invokes octavius_source_open and activates the entry — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:

## `tests\split-time-parity.test.ts` (2)

- split partitions the source range - forward — AssertionError [ERR_ASSERTION]: split must produce two pieces
- split partitions the source range - reverse — AssertionError [ERR_ASSERTION]: split must produce two pieces

## `tests\timeline-drop-placement.test.ts` (7)

- gapFit on an empty target track honors the drop position and preserves trim — AssertionError [ERR_ASSERTION]: Target track not found
- gapFit without a target track honors the drop position on an empty lane — AssertionError [ERR_ASSERTION]: The expression evaluated to a falsy value:
- gapFit into a fitting gap between clips lands at the drop time — AssertionError [ERR_ASSERTION]: Target track not found
- gapFit with no fitting gap appends after the last clip (unchanged semantics) — AssertionError [ERR_ASSERTION]: Target track not found
- gapFit without a drop time appends to the lane end (+ button path) — AssertionError [ERR_ASSERTION]: Target track not found
- save/reload and undo preserve the placed source range and position — AssertionError [ERR_ASSERTION]: Target track not found
- prepareMediaDrop converts scroll+zoom to drop time without touching the source range — TypeError: timelineElement.getBoundingClientRect is not a function

## `tests\timeline-facade-contract.test.ts` (2)

- region 1: context-menu paste mirrors in ONE native batch — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- region 3: drag lane-switch is a destination-lane single pass (Rust commit_move_full) — AssertionError [ERR_ASSERTION]: the flush must issue one local move per tick (the commit mirrors natively as one batch)

## `tests\toggle-all-batching-contract.test.ts` (1)

- D33: toggle-all runs as one local + native batch — AssertionError [ERR_ASSERTION]: local batch opens

## `tests\track-select.test.ts` (3)

- forward select on clicked track excludes clips before the click — AssertionError [ERR_ASSERTION]: selects B,C,D on V1
- Shift+click selects forward across ALL tracks (including unlinked media) — AssertionError [ERR_ASSERTION]: all-tracks reaches the unlinked forward audio clip
- empty-area click selects forward from the clicked position on all tracks — AssertionError [ERR_ASSERTION]: The expression evaluated to a falsy value:

## `tests\transition-id-parity.test.ts` (3)

- the reducer adopts the id from the command, not a fresh one — AssertionError [ERR_ASSERTION]: the transition must be stored under the WIRE id (ead4990f0368478281f03); the store has
- an explicit id is honoured — AssertionError [ERR_ASSERTION]: the caller's id must be adopted verbatim - that is what makes the two stores agree
- a transition can be removed by the id that was applied — AssertionError [ERR_ASSERTION]: applied first

## `tests\transition-placement-contract.test.ts` (2)

- an IN transition is stored with placement IN — AssertionError [ERR_ASSERTION]: the transition must be stored
- an IN and an OUT on the same clip do not collide — AssertionError [ERR_ASSERTION]: placement is part of a transition's identity — an IN and an OUT are different transitions

## `tests\transition-visual-target-guard.test.ts` (5)

- APPLY_TRANSITION on a video clip is stored — AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- UPDATE_TRANSITION with durationMs 0 is rejected, never stored — TypeError: Cannot read properties of undefined (reading 'durationMs')
- UPDATE_TRANSITION with sub-millisecond dust is rejected like zero — TypeError: Cannot read properties of undefined (reading 'durationMs')
- UPDATE_TRANSITION clamps an over-long duration and flags the warning — TypeError: Cannot read properties of undefined (reading 'durationMs')
- UPDATE_TRANSITION without a duration change passes through — TypeError: Cannot read properties of undefined (reading 'easing')

## `tests\webgpu-preview-contract.test.ts` (1)

- the monitor surface mounts one WebGPU canvas or one gated native host — AssertionError [ERR_ASSERTION]: surface must mount the canvas on the fallback path
