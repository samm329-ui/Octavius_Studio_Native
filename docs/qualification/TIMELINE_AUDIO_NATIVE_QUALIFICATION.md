# Timeline and audio qualification

Latest complete frontend run with the Rust Store probe enabled: **4,028 passed, 51 failed, 0 skipped** out of 4,079. The process exited naturally in 130.1 seconds. The previous complete run was 3,999 passed and 80 failed. The suite remains failing.

## Work verified

- Split, merge and unmerge boundary transitions and keyframe partitioning now run against the Rust Store.
- Clear-all and track removal cascade tests now verify native keyframes, markers and transitions.
- AI track, caption, ripple, merge and effect tools use native confirmation and projection reconciliation.
- Timeline media placement tests now verify native placement and undo/redo. The coordinate test supplies the missing DOM geometry.
- Audio effect targeting, updates and range replacement now use the native command path. Range serialization is a JSON round trip, not a disk reopen.
- Placement reveal now requires a confirmed native batch. An unconfirmed placement no longer emits the preview-ready event from that branch. The insertion API still returns before native confirmation.
- Focused run: **43/43 passed**, no skips. TypeScript check passed.

## Remaining failures

These are observed failures, with root causes still to be classified. A test name alone does not establish a production defect. The log is in the local temporary directory as octavius-frontend-timeline-audio-final.tap.

| File | Failures |
| --- | ---: |
| engine-upload.test.ts | 7 |
| media-relink-f09.test.ts | 6 |
| audio-effect-chain-guard.test.ts | 3 |
| effect-nested-lumetri-path.test.ts | 3 |
| media-workflow.test.ts | 3 |
| native-audio-authority-contract.test.ts | 3 |
| track-select.test.ts | 3 |
| ai-control.test.ts | 2 |
| keyframe-discovery.test.ts | 2 |
| media-project-reconciliation.test.ts | 2 |
| native-keyframe-mask-contract.test.ts | 2 |
| timeline-facade-contract.test.ts | 2 |
| agent-x-resume.test.ts | 1 |
| ai-slash.test.ts | 1 |
| color-matte-drop.test.ts | 1 |
| keyframe-removal-batching.test.ts | 1 |
| native-batch-contract.test.ts | 1 |
| native-mask-segment-contract.test.ts | 1 |
| native-persistence-contract.test.ts | 1 |
| native-transport-driver-contract.test.ts | 1 |
| null-envelope-contract.test.ts | 1 |
| project-name-repair.test.ts | 1 |
| project-switch-barrier.test.ts | 1 |
| source-monitor-store.test.ts | 1 |
| toggle-all-batching-contract.test.ts | 1 |

## Individual diagnostics

- `agent-x-resume.test.ts` — a needsInput tool registers a pending task on the live run · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `ai-control.test.ts` — duplicate_clip creates a new clip · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `ai-control.test.ts` — clear_markers removes all markers · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `ai-slash.test.ts` — slash and LLM converge on one executor: identical result objects · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `audio-effect-chain-guard.test.ts` — APPLY_EFFECT accepts a production chainable audio kind · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `audio-effect-chain-guard.test.ts` — LOAD_PROJECT quarantines unsupported effect kinds but keeps them for recovery · AssertionError [ERR_ASSERTION]: unknown kind quarantined
- `audio-effect-chain-guard.test.ts` — quick adjustment aliases survive hydration and subsequent effect edits · AssertionError [ERR_ASSERTION]: Expected values to be strictly deep-equal:
- `color-matte-drop.test.ts` — Color Matte color survives drag preparation, clip placement, save and reload · AssertionError [ERR_ASSERTION]: The expression evaluated to a falsy value:
- `effect-nested-lumetri-path.test.ts` — the Rust command writes the nested branch into the engine state · TypeError: Cannot read properties of undefined (reading 'appliedEffects')
- `effect-nested-lumetri-path.test.ts` — the engine's effect update also writes the nested branch · TypeError: Cannot read properties of undefined (reading 'appliedEffects')
- `effect-nested-lumetri-path.test.ts` — a keyframe resolves the nested value at the clip-local time · AssertionError [ERR_ASSERTION]: the clip's display.from offset must be subtracted
- `engine-upload.test.ts` — ADD_UPLOAD: adds upload to state · AssertionError [ERR_ASSERTION]: upload should be present
- `engine-upload.test.ts` — ADD_UPLOAD: preserves new additive fields · AssertionError [ERR_ASSERTION]: upload should be present
- `engine-upload.test.ts` — UPDATE_UPLOAD: patches upload fields · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `engine-upload.test.ts` — UPDATE_UPLOAD: patches objectUrl · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `engine-upload.test.ts` — UPDATE_UPLOAD: patches multiple fields at once · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `engine-upload.test.ts` — UPDATE_UPLOAD: does not affect other uploads · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `engine-upload.test.ts` — ADD_MEDIA_ASSET: preserves new additive fields · AssertionError [ERR_ASSERTION]: media asset should be present
- `keyframe-discovery.test.ts` — discovery resolves effect param names through the effect catalogue · AssertionError [ERR_ASSERTION]: display name resolved via catalogue (with the adopted [Rust] badge)
- `keyframe-discovery.test.ts` — discovery marks discrete domains for toggle/select controls · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `keyframe-removal-batching.test.ts` — K4: an effect's N keyframe tracks are removed with one history entry · TypeError: Cannot read properties of undefined (reading 'length')
- `media-project-reconciliation.test.ts` — reconcileProjectMedia: a row outside the project is adopted and its clip re-pointed · AssertionError [ERR_ASSERTION]: the external file must be handed to the shell for adoption
- `media-project-reconciliation.test.ts` — reconcileProjectMedia: a row that cannot be adopted is reported, never deleted · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `media-relink-f09.test.ts` — F-09 findMissingUploads flags only unresolvable stored paths · AssertionError [ERR_ASSERTION]: Expected values to be strictly deep-equal:
- `media-relink-f09.test.ts` — F-09 relink publishes one batch and preserves asset identity · AssertionError [ERR_ASSERTION]: {"ok":false,"reason":"upload-not-found","relinkedClips":0,"skipped":[]}
- `media-relink-f09.test.ts` — F-09 rejection leaves row, asset and clip intact and permits retry · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `media-relink-f09.test.ts` — F-09 distinct assets sharing a path are never repointed together · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `media-relink-f09.test.ts` — F-09 probe failure and stale preparation never submit · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `media-relink-f09.test.ts` — F-09 unknown receipt is reported without retrying · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `media-workflow.test.ts` — M3: a confirmed acquisition lands in the Agent Browser folder · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `media-workflow.test.ts` — M4: place mirrors once, delegates to the existing path, verifies · AssertionError [ERR_ASSERTION]: {"ok":false,"error":"The library asset could not be confirmed in the project view. Refresh the project before placing it."}
- `media-workflow.test.ts` — M5: mixed-outcome chain — import, skip-next, human pause, resume, library, timeline · AssertionError [ERR_ASSERTION]: {"ok":false,"error":"The library asset could not be confirmed in the project view. Refresh the project before placing it."}
- `native-audio-authority-contract.test.ts` — a true second source (blob + nativePath) is still double coverage · AssertionError [ERR_ASSERTION]: a web-playable src next to a native path is diagnostic metadata
- `native-audio-authority-contract.test.ts` — web metadata on one clip cannot silence native playback for the timeline · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `native-audio-authority-contract.test.ts` — objectUrl/previewUrl next to a native path are still double coverage · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `native-batch-contract.test.ts` — menu-bar onPaste wraps its ADD_CLIP loop in a native batch · AssertionError [ERR_ASSERTION]: menu-bar onPaste must open/close a native batch around its ADD_CLIP loop
- `native-keyframe-mask-contract.test.ts` — keyframe store per-op functions mirror natively (no silent local-only edits) · AssertionError [ERR_ASSERTION]: use-keyframe-store must mirror per-key edits natively (keyframeAdd()
- `native-keyframe-mask-contract.test.ts` — K1: per-key mirrors pair with a local-only whole-track leg · AssertionError [ERR_ASSERTION]: five per-key ops plus the rollback re-sync keep the local-only leg
- `native-mask-segment-contract.test.ts` — intelligent mask controls invoke native segmentation with normalized point prompts · AssertionError [ERR_ASSERTION]: prompts must be canvas-normalized point coordinates carrying polarity
- `native-persistence-contract.test.ts` — Open hydrates locally via LOAD_PROJECT (Rust rejects LoadProject by design) · AssertionError [ERR_ASSERTION]: the hydrate helper must replace the local project via LOAD_PROJECT
- `native-transport-driver-contract.test.ts` — undo/redo push store truth into the native clock (no clock divergence) · AssertionError [ERR_ASSERTION]: the shared history action must re-sync the clock (off-shell) or hydrate Rust truth (on-shell)
- `null-envelope-contract.test.ts` — G1: split temporaryIds reconcile via TransactionReceipt and preserve downstream references · AssertionError [ERR_ASSERTION]: The expression evaluated to a falsy value:
- `project-name-repair.test.ts` — project names survive storage and render in the navbar · AssertionError [ERR_ASSERTION]: Expected values to be strictly deep-equal:
- `project-switch-barrier.test.ts` — dispatches are refused while a project switch is in progress and resume after · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `source-monitor-store.test.ts` — openSource invokes octavius_source_open and activates the entry · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `timeline-facade-contract.test.ts` — region 1: context-menu paste mirrors in ONE native batch · AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
- `timeline-facade-contract.test.ts` — region 3: drag lane-switch is a destination-lane single pass (Rust commit_move_full) · AssertionError [ERR_ASSERTION]: the flush must issue one local move per tick (the commit mirrors natively as one batch)
- `toggle-all-batching-contract.test.ts` — D33: toggle-all runs as one local + native batch · AssertionError [ERR_ASSERTION]: local batch opens
- `track-select.test.ts` — forward select on clicked track excludes clips before the click · AssertionError [ERR_ASSERTION]: selects B,C,D on V1
- `track-select.test.ts` — Shift+click selects forward across ALL tracks (including unlinked media) · AssertionError [ERR_ASSERTION]: all-tracks reaches the unlinked forward audio clip
- `track-select.test.ts` — empty-area click selects forward from the clicked position on all tracks · AssertionError [ERR_ASSERTION]: The expression evaluated to a falsy value:

## Qualification limits

The Store probe does not exercise real Tauri IPC, WebView presentation, physical audio output or export pixel parity. Release desktop acceptance remains open. Audio-session sync was unavailable in the range test host, so DSP playback was not verified. The remaining audio guard and media lifecycle tests require further investigation.
