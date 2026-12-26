# Implementation status

The migration has changes in every phase, with focused verification. The full v2.1 migration and real-world qualification remain incomplete.

## Repository protection

The external backup `C:/Users/jishu/AppData/Local/Temp/octavius-prechange-20261225-222828` contains the original staged and unstaged patches, status, and 1,007 untracked files. Original HEAD was `b48757c94b56c7bf84d8af3a6b9149dbc9fe3595` on `production-readiness`. No reset, clean, commit or push was performed. Intentionally disabled feature gates were retained.

## Phase status

| Phase | Implementation and remaining work |
|---|---|
| 0 | Baseline and backup recorded. Original hardware performance remains unmeasured. |
| 1 / T6a | Per-channel source-frame peaks, weighted merging, bounded analysis, disk chunks, cancellation and stream selection implemented. Fixed decoded-channel geometry and FFmpeg sample trimming. Two-stream AAC comparison passed. Long-source, codec and desktop waveform qualification remain. |
| 2 / T6b | Epoch clock, stamped PCM rates, device-delay history, bounded device-rate conversion and PCM accounting implemented. Offline clock and filter tests passed. Real device timing, underruns, callback cost and long-session DSP parity remain unverified. |
| 3 / T1 | Drag batching, trim and keyframe cancellation, effect coalescing and text/subtitle commit boundaries improved. Native batch failures request reconciliation after close. A single gesture identity and coordinated cross-panel cancellation and receipt handling remain incomplete. |
| 4 / T2 | Existing interval index updates stable spans and small clip insertions/removals. Membership updates remap snapshot positions, retain sorted span order and rebuild the tree and lookup tables. Descriptors identify insertions, removals, updates, track order and transition partners. Reordered survivors, transition topology and larger edits use full rebuild. Store-originated descriptors and fully incremental ripple/overwrite remain unimplemented. |
| 5 / T3/T4 | Indexed dependency lookups, bounded clip evaluation reuse and font shaping reuse implemented. Full dependency expansion and intermediate cache contracts for every effect, text, adjustment and routing path remain incomplete. |
| 6 / T5 | Raster-size publication fence and owner-local GPU/decoder retention controls implemented. GPU fence, residency, latency and concurrent media qualification remain incomplete. |
| 7 / T7 | Noncritical reservations cover waveform, Audio Lab, bake, export preparation and optional render-ahead warming. Process-tree private memory is sampled separately from tracked bytes. Complete GPU/child allocation accounting and all background job integrations remain incomplete. |
| 8 / T8a | Audio flush errors and cancellation before promotion are checked. Frame timing arithmetic widened and export preparation admits background work. Full playback/export pixel and audio parity remains unverified. |
| 9 / T8b | Hidden Audio Lab and video scopes release panel work; selector snapshots stabilized. Browser process overhead, other panel lifecycles and interactive resource measurements remain incomplete. |

`CHANGELOG.md` records implementation boundaries and rollback. `CHANGED_FILES.md` lists paths changed since the protected baseline. `TEST_EXECUTION_LOG.md` records commands, budgets and outcomes, including failures and interruptions. Resource samples for later commands are in the corresponding `.resources.jsonl` files. `VERIFICATION_SUMMARY.md` records the final build identity and focused results. `QUALIFICATION.md` lists remaining runtime gates.


## Correctness and resource ownership closure

Repository branch `production-readiness`, HEAD `b48757c94b56c7bf84d8af3a6b9149dbc9fe3595`. Baseline had 80 tracked status entries and 1,040 individual untracked paths. The compact status listing collapsed these into 48 untracked entries. Before adding this journal and evidence, there are 88 tracked status entries and 1,046 individual untracked paths. Staged path count is 0. Baseline patches and source copies are in `C:\Users\jishu\AppData\Local\Temp\octavius-closure-97jhtehh`. The external snapshot remains untouched. Original executable SHA-256 is `4df84b445c267daa65f6e7f685ffdd13efc27b979f6665f97a321a6d1618dde7` (baseline match: True). No reset, clean, stash, branch switch, commit or push was performed.

Implementation status is partial. Native Store retains authority. Scoped projection transactions and atomic native gesture batches cover drag, trim and curve commits; general dispatch is tracked for reconciliation. Text composition is locally buffered. Evaluation reuse is bounded and unsupported cases use reference evaluation. Export retains admission through execution and Audio Lab uses a geometry-dependent estimate. Existing feature gates remain unchanged.

Test status is focused only. See the command records and failures in TEST_EXECUTION_LOG.md. Runtime qualification is unverified. There is no claim of full editing, GPU, device or production qualification.

The isolated desktop debug build is `D:\octavius-closure-target-97jhtehh\debug\octavius-tauri-shell.exe`, SHA-256 `a026d5fd6aa03718b432ac5d36500d859db7070969a78f0c44b9eb569e1276d0`. It does not replace the preserved candidate.

Final status after journal evidence was added was 88 tracked entries, 1,080 individual untracked paths and no staged paths. The branch and HEAD were unchanged. The preservation check found only the intended preexisting untracked source change in `clip_cache.rs`. The external snapshot's three file hashes and the original executable hash matched the baseline. See [preservation evidence](phase22-preservation.log).

## Integrated correctness follow-up

The earlier prechange manifest contains 1,007 paths. The later closure baseline contains 1,040 individual Git-untracked paths. Comparing the preserved path lists found all 1,007 earlier paths in the later list and 33 additional paths. The compact status count of 48 refers to collapsed entries, not files. These are separate captures.

The production TypeScript dispatcher and command mailbox passed an opt-in round trip through the real Rust Store using a JSON-lines test transport. Linked moves, ripple trim, declined batch atomicity, effect edits, undo/redo and project replacement were exercised. The fixture also reproduced the legacy shared-batch cancellation hazard. The test transport does not exercise Tauri IPC, WebView events or presentation. Legacy effect and agent ownership remains open.

An isolated debug build used a distinct application identifier and a separate target directory. The attempted desktop launch was blocked by tool policy. No interactive desktop session or physical hardware qualification was completed. The preserved candidate was left in place.

The final export fixture held a real background reservation across the canonical pipeline, observed it during rendering, and verified release after cancellation and a missing-source failure. It also checked that a second reservation exceeding the background cap was denied. This models the shell worker's guard scope and does not exercise its admission wait loop or Tauri command.

The preservation comparison found nine additional caption-style files changed since the follow-up snapshot, alongside the intended test-only export change. Their author was not established. These changes were left intact. The snapshot and current tree therefore differ beyond this follow-up's edits. See [the comparison](phase25-preservation.log).
