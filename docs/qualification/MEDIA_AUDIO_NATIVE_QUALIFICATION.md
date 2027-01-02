# Media, audio and native integration qualification

## Latest frontend run

**4,062 passed, 19 failed, 0 skipped out of 4,081.** The full suite exited naturally in 127.3 seconds with the Rust Store probe enabled. The previous recorded run had 4,028 passed and 51 failed out of 4,079. The suite remains failing and release acceptance remains open.

The probe exercises the production command router against a Rust Store. It does not exercise real Tauri IPC, WebView presentation, physical audio output or a release desktop build.

## Implementation and evidence

- Media upload, relink, project reconciliation, workflow, audio authority, track selection and nested effect tests now exercise the native Store where applicable. External media and audio services are mocked where the test has no device or filesystem service.
- AI placement waits for native confirmation and projection reconciliation. A committed placement whose view fails to reconcile returns the clip identity and a committed indication so callers can recover without repeating the edit. Ordinary interactive placement remains asynchronous.
- Native effect insertion rejects analysis and clip-transform audio kinds and rejects unrecognized kinds on audio clips. Existing quick-adjustment aliases are retained for insertion compatibility.
- AI control and slash-command mutations now use the native Store fixture. The clarification registration test uses an ungated test tool and separately verifies that unqualified silence removal is blocked.
- The focused AI run passed 30/30. TypeScript checking and the Rust probe build passed. The earlier focused media/audio run passed 68/70, with two legacy hydration expectations still failing.

## Remaining failures

These are observations and provisional dispositions. A failing assertion alone does not establish a production defect.

| Test area | Count | Investigation needed |
| --- | ---: | --- |
| Audio effect hydration | 2 | Tests expect quarantine during projection replacement. Native load-time compatibility policy and renderer-supported aliases need verification before changing persisted projects. |
| Color Matte | 1 | Placement and storage round trip still fail in the legacy test host. Verify against native placement and actual persistence. |
| Keyframe discovery and removal | 3 | Check catalogue metadata and native atomic removal with real Store fixtures. |
| Native batch and keyframe contracts | 3 | Source assertions expect older per-key or local mirroring paths. Verify equivalent native behavior before updating assertions. |
| Mask segmentation contract | 1 | Source-pattern assertion no longer matches the component wiring. Verify normalized prompts and native result handling. |
| Persistence and project lifecycle | 4 | Open hydration, temporary-ID reconciliation, project name storage and switch barrier need native integration checks. |
| Transport and source monitor | 2 | Verify native clock synchronization after history operations and source-open response handling. |
| Timeline facade and track batching | 3 | Check paste, lane movement and output toggling against native transaction behavior. |

The full run log was written to the local temporary directory as `octavius-frontend-qualification-final.tap`. It is not a checked-in evidence artifact.

## Independent release gates

1. Resolve or explicitly classify every remaining frontend failure, preserving behavioral coverage and native transaction checks.
2. Verify desktop preview handoff, playback, seeking, overlays and graceful shutdown in a release build.
3. Verify physical audio output, synchronization, underruns and effect playback. Simulated transport and mocked audio sessions do not establish device quality.
4. Compare fixed-frame preview and exported output for text, captions, effects and audio. Measure combined workloads on target hardware.

No desktop release qualification or full preview/export parity is claimed by this run.

## Individual remaining failures

- `tests\audio-effect-chain-guard.test.ts` — LOAD_PROJECT quarantines unsupported effect kinds but keeps them for recovery
- `tests\audio-effect-chain-guard.test.ts` — quick adjustment aliases survive hydration and subsequent effect edits
- `tests\color-matte-drop.test.ts` — Color Matte color survives drag preparation, clip placement, save and reload
- `tests\keyframe-discovery.test.ts` — discovery resolves effect param names through the effect catalogue
- `tests\keyframe-discovery.test.ts` — discovery marks discrete domains for toggle/select controls
- `tests\keyframe-removal-batching.test.ts` — K4: an effect's N keyframe tracks are removed with one history entry
- `tests\native-batch-contract.test.ts` — menu-bar onPaste wraps its ADD_CLIP loop in a native batch
- `tests\native-keyframe-mask-contract.test.ts` — keyframe store per-op functions mirror natively (no silent local-only edits)
- `tests\native-keyframe-mask-contract.test.ts` — K1: per-key mirrors pair with a local-only whole-track leg
- `tests\native-mask-segment-contract.test.ts` — intelligent mask controls invoke native segmentation with normalized point prompts
- `tests\native-persistence-contract.test.ts` — Open hydrates locally via LOAD_PROJECT (Rust rejects LoadProject by design)
- `tests\native-transport-driver-contract.test.ts` — undo/redo push store truth into the native clock (no clock divergence)
- `tests\null-envelope-contract.test.ts` — G1: split temporaryIds reconcile via TransactionReceipt and preserve downstream references
- `tests\project-name-repair.test.ts` — project names survive storage and render in the navbar
- `tests\project-switch-barrier.test.ts` — dispatches are refused while a project switch is in progress and resume after
- `tests\source-monitor-store.test.ts` — openSource invokes octavius_source_open and activates the entry
- `tests\timeline-facade-contract.test.ts` — region 1: context-menu paste mirrors in ONE native batch
- `tests\timeline-facade-contract.test.ts` — region 3: drag lane-switch is a destination-lane single pass (Rust commit_move_full)
- `tests\toggle-all-batching-contract.test.ts` — D33: toggle-all runs as one local + native batch
