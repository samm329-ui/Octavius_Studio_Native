# V2.1 completion verdict

**INCOMPLETE.** The release executable and MSI were built, and substantial offline verification passed. The independent legacy cancellation defect remains open. Production desktop interaction, physical audio, GPU lifecycle and integrated resource qualification remain unverified. The MSI contains a diagnostic executable and is unsigned. Do not approve this candidate for production release.

## Scope and evidence

The mission started from branch `production-readiness`, HEAD `b48757c94b56c7bf84d8af3a6b9149dbc9fe3595`. The baseline and protected hashes are described in [PRESERVATION_REPORT.md](PRESERVATION_REPORT.md). Exact command arguments, working directories, PIDs, UTC times, exit codes, source fingerprints and outcomes are in the phase JSON records linked from [TEST_EXECUTION_LOG.md](TEST_EXECUTION_LOG.md). Each record has a corresponding combined stdout/stderr log and process-tree sample file. Earlier evidence remains in place.

The release build used source fingerprint `fe9c7e47691b79cda3d2fdb6938a91b6f9d80b270405874751caf1879933cc0d`. The final test run used `fd476aa7830622be43f5a89e7fb4baaeb73b49977ca12a6a800ae573c47784a7`. The intervening changes were test-only additions to the clipboard contract and scoped cancellation integration coverage. The production code was unchanged. The fingerprint covers modified and untracked source files under the runner's configured suffixes, plus HEAD and the index patch. It excludes documentation and unchanged tracked files.

## What changed and why

- Nested cancellation used a caller snapshot while leaving outer batch bookkeeping active. Rust `dispatch.rs` and the TypeScript engine store now retain nested checkpoints. Rust restores the associated clip-edit and audio-structure bookkeeping. The project-load path closes the local batch lifetime. Nested undo and redo are covered. Checkpoint copies cost memory proportional to project size.
- Rejected fenced gesture receipts were not retained consistently. `dispatch_fenced.rs` records rejection receipts and clears checkpoints during lifecycle rollback. The fenced batch holds the Store lock, rejects an existing legacy batch and rolls back rejected commands without advancing the fence. Reusing an ID with a different payload is rejected.
- Timeline paste now submits a single fenced native batch after constructing the commands. A real Store probe verifies a rejected scoped batch preserves another control's edit and its undo history. This is an atomic batch contract, and it does not solve independently owned long-lived legacy batches.
- The interval-cache test expected a rebuild for every revision. It now checks structural reuse and invalidation on track and same-revision structural changes. A CPU scaling example compares indexed evaluation with a reference and records build, bind and edit costs.
- UI source-contract tests and their transport doubles were updated for scoped projection and atomic batch boundaries. Negative checks cover missing boundaries and direct bypasses. The missing historical vendor attribution file was recovered into its previously absent path and matched the existing pinned hash.

See [IMPLEMENTATION_INVENTORY.md](IMPLEMENTATION_INVENTORY.md) for the affected files and [BLOCKERS.md](BLOCKERS.md) for unresolved causes and recovery requirements.

## Results

| Area | Evidence and state |
|---|---|
| Store and editing | `phase26-store-suite` passed 318 with 1 ignored. `phase29-store-integration` and `phase50-scoped-regression` passed through production TypeScript dispatch and a real Rust Store using JSON-lines transport. Independent legacy cancellation remains reproducible. |
| UI | `phase51-ui-types-final` passed. `phase52-ui-suite-final` passed 4,206 tests with the native Store probe enabled. These tests do not run the Tauri WebView or physical input. |
| Audio | `phase27-audio` passed 151 with 1 ignored. Offline device-clock, conversion and callback-safety tests passed in the recorded playback run. `phase58-playback-nonexport` passed 282 tests before its memory guard stopped the run at the text group. `phase59-playback-render` passed the focused text group. The full playback suite has no final passing result. No physical loopback or AV timing measurement was made. |
| Evaluation | `phase27-evaluation` passed 479. The focused cache test passed after the original stale expectation failed. |
| GPU and export | Real GTX 1650 pipeline creation passed in phases 28 and 56. Readback cancellation accounting and export reservation/failure cleanup fixtures passed. A 30-frame GPU parity fixture measured 45.088 dB PSNR and mean absolute byte difference 0.641. The CPU color fixture measured 1.164 mean byte difference. These results do not cover device loss, desktop admission or full project parity. |
| Release | Webpack frontend and optimized locked Rust release passed. MSI packaging passed with WiX warnings and includes `chrome_launch_probe.exe`. NSIS failed twice with a mapping error. Both executable and MSI are unsigned. No installation or interactive launch was performed. |
| Preservation | Protected paths and all three previous executables matched the baseline. Branch, HEAD and staged patch remained unchanged. See the machine-readable comparison for mission changes and limitations. |

## Decoding and timing

`rust/export/crates/audio/src/lib.rs` uses `SourceReader::open` with Symphonia and an FFmpeg raw float PCM fallback. `decode_audio_range_selected` selects a bounded range and can use the cancellable FFmpeg path. Playback uses the shared mixer preparation in `audio_session.rs`; export shares the decoding and mixing implementation. Ordinary playback and export do not require a WAV intermediate.

`apps/desktop/src-tauri/src/commands/media.rs::octavius_extract_audio` explicitly creates a PCM WAV for extraction. Audio Lab and other feature-specific workflows also use WAV artifacts where requested. The two-stream AAC comparison in `phase1-stream-metrics` establishes the recorded short fixture only. Physical endpoint timing, sustained underruns and AV drift remain unmeasured.

## Scaling and resource evidence

The synthetic CPU benchmark in `phase28-timeline-scaling` used 120 evaluations and five reference comparisons per size. It excludes media decoding, rendering and UI presentation.

| Clips | Index build µs | Estimated index bytes | Bind µs | Edit evaluation µs | Evaluation p95 µs |
|---:|---:|---:|---:|---:|---:|
| 100 | 459 | 8,839 | 269 | 194 | 10.8 |
| 2,000 | 2,918 | 212,463 | 4,151 | 1,890 | 12.6 |
| 10,000 | 9,849 | 1,049,903 | 14,422 | 8,651 | 13.1 |

The release build reached 3,661.3 MiB sampled process-tree private bytes and 2,172.0 MiB summed RSS. Minimum system available memory was 187.8 MiB. The interrupted playback retry reached 2,851.0 MiB private and 83.1 MiB available before its guard stopped it. The non-export retry also hit the system availability guard, with the final sample at 474.6 MiB available and 452.2 MiB of tree private memory. Other applications contributed to system pressure, though their individual contribution was not measured over the run. These are approximate one-second samples and do not measure application runtime. RSS may double-count shared pages. CPU estimates and all phase samples are in [mission-resource-summary.json](mission-resource-summary.json) and the individual resource files.

`phase56-gpu-counter-test` collected 12 Windows GPU counter samples but matched no test PID. The reported zero is not a GPU memory measurement. No realistic simultaneous editing workload or full process-tree application measurement was possible without the desktop session.

## Release artifacts

| Artifact | Recorded identity |
|---|---|
| `D:/octavius-v21-mission-candidate-9d826cb1/octavius-tauri-shell.exe` | 91,326,464 bytes, version 0.1.0, SHA-256 `63F645E4A9ACBCA815E9EA39CBCF4F83917179ED79651787EAFF3C2D7E7FC30D` |
| `D:/octavius-v21-package-msi-9d826cb1/release/bundle/msi/Octavius Studio_0.1.0_x64_en-US.msi` | 929,661,580 bytes, SHA-256 `0D8CB4EB91469EB150715BD26119B8391AA4CEFE453A5B640F933BC9DEC86921` |

The configured application identifier is `studio.octavius.editor`. MSI metadata reports Octavius Studio 0.1.0 and 1,091 files. It includes the diagnostic probe. WiX emitted ICE40, ICE57 and ICE61 warnings. The executable imports GStreamer, GLib and MSVC runtime DLLs among system libraries. Direct imports were inspected without launching it. Installation, upgrade, signing, dependency resolution on a clean machine and runtime behavior remain unverified.

The default NSIS and a zlib retry both reported `Internal compiler error #12345: error mmapping datablock to 15857118`. Large bundled runtime resources are a plausible contributing factor. The precise cause is unproven. The [NSIS discussion](https://nsis-dev.github.io/NSIS-Forums/html/t-62258.html) provides context for large datablocks. The [Tauri issue](https://github.com/tauri-apps/tauri/issues/15325) describes a binary-discovery limitation relevant to the diagnostic inclusion. The repository's diagnostic entry point was preserved pending a deliberate packaging decision.

## Remaining qualification

Resolve explicit ownership for long-lived legacy edits and test overlapping cancellation, stale requests and history. Then run the exact release in an approved desktop session, covering linked edits, trim, effects, IME, project replacement, reconciliation and panel teardown. Qualify audio loopback and AV drift, GPU loss/recreation and outstanding submissions, complete export parity and cancellation, and concurrent OAMR workloads at the three project sizes. Resolve packaging and signing findings, install and upgrade on a clean system, and repeat release checks. [QUALIFICATION.md](QUALIFICATION.md) records the gates.

The earlier desktop launch was rejected with `blocked by policy`. No alternate launch was attempted. The available endpoint inventory did not establish authorized physical loopback support. No hardware timing or interactive result is claimed.
