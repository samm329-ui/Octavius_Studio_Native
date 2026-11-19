# Preview Optimization — Acceptance Gates and Evidence Record (2026-11-17)

Decision recorded: Phases 1 and 2 accepted provisionally. Phase 3 (shared-texture
presentation) is classified as an architectural blocker and is **not** in
production. The architecture is unchanged pending new measurements.

This is a fourth, separate record. The three phase reports remain independent:
- `PREVIEW_PHASE1_STARTUP_OPTIMIZATION_REPORT.md` — measured startup changes.
- `PREVIEW_PHASE2_LIVE_PLAYBACK_REPORT.md` — structural copy reductions.
- `PREVIEW_PHASE3_GPU_RESIDENT_REPORT.md` — blocker + S1–S4 spike plan.

## Outstanding acceptance gates (not yet met)

- [ ] 4K A/B capture: same media, project, sequence FPS, preview quality, hardware.
- [ ] Startup-to-first-present measurement (not only GPU init time).
- [ ] Playback FPS, frame delivery latency, dropped frames, overrun counts.
- [ ] CPU utilisation, GPU utilisation, memory allocation/copy measurements.
- [ ] No regression in effects, masks, transitions, transforms or blend modes.
- [ ] Paused inspection remains Full quality.
- [ ] Seek and manual still rendering remain Full quality.
- [ ] FrameStream/ORPV fallback remains functional.
- [ ] WebGPU primary and WebGL2 fallback both remain functional.
- [ ] Export behaviour untouched.

## Remaining work order (isolated; one benchmark + regression gate each)

1. Controlled 4K A/B capture (highest priority).
2. Reader-buffer ownership (`Arc<Vec<u8>>` or pooled), avoiding unbounded retention.
3. Tap-from-frame copy removal — trace ownership across decoder → renderer →
   delivery → tap before changing the data model.
4. Full async readback state machine — bounded, non-blocking, resilient to stale
   frames, device loss and shutdown.
5. S1/S2 shared-texture spike — standalone, no production architecture change.

## Test-failure evidence (retained, not silently counted as passing)

Four raw artifacts are kept alongside this file:

| Artifact | Result |
|---|---|
| `TEST_EVIDENCE_HEAD_decoder_ping.txt` | Clean worktree at HEAD (no working-tree changes), `-p ner-decoder bounded_runner_`: 1 passed, **2 failed** (same `ping -n 30` child-kill assertions at `tests.rs:404` and `tests.rs:462`). Proves the two decoder failures are pre-existing. |
| `TEST_EVIDENCE_HEAD_full_shell.txt` | Clean worktree at HEAD: shell lib **1068 passed, 0 failed**. |
| `TEST_EVIDENCE_WORKTREE_full_shell.txt` | With all Phase 1/2 changes applied, quiet machine: shell lib **1069 passed, 0 failed**. |
| `TEST_EVIDENCE_HEAD_browser_perception.txt` | Clean worktree at HEAD: `perception_parse_runs_in_background_and_measures` passes in isolation. |

Interpretation: the two decoder `ping`-based child-kill tests fail deterministically
at HEAD and are pre-existing. The browser-perception test failed in 3 of 5
full-suite runs performed while the machine was loaded by concurrent release
builds and app captures, but passes at HEAD and in the working tree when the
machine is quiet. It is therefore recorded as a **load-sensitive flaky test**,
not a passing test and not a regression. The raw outputs above are the retained
evidence; no failure has been hidden or reclassified as a pass.

Verification commands used for the evidence (reproducible):
```
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib
cargo test --manifest-path rust/export/crates/decoder/Cargo.toml -p ner-decoder bounded_runner_
```
The HEAD runs used a detached `git worktree` at `10eaf8c60` with the gitignored
`browser-runtime/` assets copied in, and `CARGO_TARGET_DIR=D:\octavius-tauri-target`.
The worktree was removed after the artifacts were saved.

## Why the 4K A/B has not been executed here

The original 4K project still exists at
`C:\Users\jishu\AppData\Roaming\studio.octavius.editor\projects\project-d90e4ec2b408425281075`
(with `assets/d8f05b2076e5b29c.mp4`, the 3840×2160 source in the baseline log).
The shell has no CLI/env path to open a project by path — boot hydration is
driven by the frontend — so switching the active project requires GUI action
that would change the user's active session. No project state was modified.
The A/B capture is therefore prepared but not executed; authorisation or a
frontend-driven project switch is required.
