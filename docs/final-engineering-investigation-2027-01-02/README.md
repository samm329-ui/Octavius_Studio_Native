# Octavius Studio Native engineering investigation

## Decision

**The complete application is not qualified for production acceptance.** The rebuilt desktop application and frontend build succeeded, and a bounded legacy playback smoke test completed. The serial Rust suites reported failures, the clean Windows deployment gate remains open, and Windows performance recording was denied. GStreamer remains experimental and the legacy reader remains the production default.

This report records the evidence obtained on the development machine. The source inventory is comprehensive as a file index, and the declaration and documentation indexes are navigation aids. They do not establish a manual line-by-line audit or exhaustive execution of every feature. The remaining gates are recorded in [the consolidated ledger](qualification-ledger.csv).

## Evidence and architecture

- [Architecture and ownership](architecture.md) describes the source-confirmed boundaries and includes a Mermaid diagram.
- [Source inventory](source-inventory.csv) contains hashes of 8,763 tracked and nonignored untracked files at the start of the investigation. [Initial worktree status](worktree-status.txt) preserves the starting state.
- [Source declarations](source-declarations.csv), [TypeScript imports](typescript-imports.csv) and [documentation headings](documentation-index.csv) support navigation. The indexes use lexical matching and can miss generated or indirect behavior.
- [Feature inventory](feature-inventory.csv) lists Cargo features, Tauri registrations and literal IPC and event sites. Conditional registrations and dynamically constructed names require separate review.
- Cargo metadata is included for the engine, export and desktop workspaces. The root manifest is empty and cannot be used as a Cargo workspace.
- [The ledger generator](build-ledger.py) produces the consolidated capability ledger. A source anchor or test filename is evidence of presence only.

The React editor keeps interaction and presentation state. The dispatch facade routes substantive edits through native commands and reconciles revisions. The Rust store and core own canonical project operations and history. The desktop host coordinates transport, preview scheduling and native presentation. Evaluation, rendering and media providers serve preview and export. CPAL owns audio output and transport owns the clock. These boundaries do not by themselves prove output parity.

## Confirmed defects and corrections

| Finding | Correction and evidence |
| --- | --- |
| Missing media dimensions could wrap when converting an unsigned 64-bit value to a 32-bit width or height during save-time asset synthesis. | `persistence_ops.rs` now uses checked conversion and leaves out-of-range dimensions absent. The focused `synthesized_asset_dimensions_do_not_wrap` test passed. See `dimension-cast-before.log`, `dimension-cast-repro.log` and `dimension-regression-test.log`. |
| Export test snapshots and a desktop test fixture omitted newly required fields. | Added the square-pixel default to the affected export fixtures and the nil project epoch to the desktop fixture. The initial compiler errors are retained in the original logs. |
| Adopted media crates referenced missing test modules and test-only dependencies. | Removed references to absent modules, added focused buffer and interleave contract tests, and restored test dependencies. Added a local test-only helper for deterministic boundary inputs and synthetic VMD fixtures. This helper does not recreate the original upstream test suite. |
| The optional media serde feature lacked derive support. | Enabled serde's derive feature in the media manifest. The all-feature media library test passed with a reduced hostile-input workload and workspace-local temporary storage. |
| A desktop payload test omitted the serialized `native_presented` field. | Updated the expected field list to match the actual serialized contract. Desktop retesting is recorded separately. |
| README described content edits as immediately committed in the frontend. | Corrected the architecture text and diagram to reflect native fenced dispatch and local presentation updates. |
| The Next development launcher used its default port while Tauri expected port 3001. | The launcher now passes `--port 3001`. A host HTTP request returned 200 with the title Octavius Studio. See `dev-server-current-http.json` and `dev-server-http-elevated.json`. |
| Several export tests assumed paired dissolves were represented by complementary clip opacity. | Updated the tests to check the current single-transition-node contract and eased progress. Additive dissolve retains the separate opacity path. The original failures are in `export-all-serial.log`. |
| A compositing test expected gamma-space values and an audio fade test used full-scale input. | Updated the compositing expectation to the existing linear-light reference and reduced the fade fixture amplitude below the master limiter ceiling. These are test expectation corrections. |

## Builds and tests

The frontend typecheck, browser typecheck, Next production build and Tauri frontend build passed. The rebuilt Tauri desktop executable also built successfully with the custom protocol feature. Logs are retained alongside this report.

The focused native dimension regression passed. The default and product-feature craft audio/media tests passed. The product-feature run reported 277 passing tests across its four test binaries. The optional media all-feature run passed 393 library tests with `CRAFT_HOSTILE_DIVISOR=100`. An earlier attempt failed on Windows temporary-directory permissions and the earlier compile attempt exposed the missing serde derive feature. Both logs are preserved.

The export suite compiled after the snapshot fixture updates. Typography certification then failed its forensic-trace hash. Two independent executions on this host produced identical new artifacts. The snapshot, canonical evaluation and capability report matched their references. Frames 8 and 19 differed in rendered pixels, with corresponding changes in the trace's luminance values. The observed artifacts are in `certification-observed/`. The exact rendering change responsible for the difference remains unproven. Reference artifacts were preserved.

The full UI suite did not achieve a clean pass. Two runs each lost one esbuild service process under concurrent workload. Both affected test files passed in isolation. The final full run reported 3,916 passed, 1 failed and 155 skipped. The scoped lint run passed, while full lint and Rust formatting checks reported existing violations. The trace analyzer Python test passed.

The first desktop library run reported 1,438 passed, 21 failed and 2 ignored. Failures included native-preview presentation checks, monitor sidecar expectations, instrumentation source assertions, resource-reclaimer behavior and a cross-dissolve pixel assertion. The raw log records the exact test names and panic messages. A direct serial invocation lacked native DLL search paths and could not start. The first Cargo serial rerun was interrupted by memory exhaustion. The later serial run completed with 20 failures and 3 ignored tests across completed binaries. See `desktop-all-serial.log`.

## Desktop and performance evidence

The rebuilt legacy smoke used an isolated project with a repository video and generated audio, eight seconds of requested playback, active edits and Windows loopback capture. See `desktop-current-build/` and its `legacy-summary.json`. It recorded a first new frame at about 773 ms, 20 render underruns, zero reported device underrun frames and three valid drift samples with a maximum of 13,605 microseconds. The sampled process tree peaked at approximately 1.16 GB private memory. This was a short development-host run during compilation and cannot establish sustained performance or parity.

The experimental GStreamer run initially failed before playback because the WebView navigated to a browser error page. With the corrected localhost server running, the page loaded and the playback probe still failed to establish playback with a native frame. See `desktop-gstreamer-localhost/`. The worker executable was an existing development build and was not independently rebuilt for this smoke.

Windows Performance Recorder refused CPU, GPU and disk recording with error `0xc5585011`. No ETL trace was captured. The failure was reproduced with elevated execution. Sampled process-tree CPU and memory data cannot identify scheduler or GPU root causes. See `wpr-start.log` and `wpr-status.log`.

The separate `desktop-resource-sample/` run captured startup counters but failed before playback. Its sampler consumed about 31.5 CPU seconds over 62.8 wall seconds. It cannot establish playback resource usage.

## Remaining acceptance gaps

Clean Windows installation, uninstall and SDK-independent playback remain blocked because no clean VM or qualified installer was available. The existing development-host runtime does not prove deployment isolation. Long-duration editing, independent codec and VFR frame-identity corpora, multilingual typography and HDR parity, device-loss recovery, and sustained physical audio continuity remain unqualified. The ledger identifies the evidence and missing gate for each subsystem.

The investigation preserved historical evidence and the pre-existing working tree. No release migration or architectural rewrite was performed. The results do not justify promoting the experimental reader.

## Completed serial runs

The export, engine and desktop suites each returned exit 101. The counts below cover completed test binaries in the serial logs. They exclude separately reported frontend tests.

| Workspace | Passed | Failed | Ignored | Evidence |
| --- | ---: | ---: | ---: | --- |
| Export | 2,653 | 38 | 15 | export-all-serial.log |
| Engine | 2,682 | 32 | 13 | engine-all-serial.log |
| Desktop | 1,445 | 20 | 3 | desktop-all-serial.log |

The runs used one Cargo build job and one test thread. The [test summary](test-results.json) lists failing tests and per-binary counts. These runs precede the focused corrections. The [consolidated ledger](qualification-ledger.csv) records the original failures and any successful focused rechecks.

## Additional findings and corrections

- The integration manifest SHA-256 implementation produced incorrect digests and included an invalid expected digest. It now uses the workspace's existing sha2 dependency, with standard test vectors. See the original export log and `focused-mds.log`.
- Fresh-process VCS tests expected a marker at the beginning of a line. The Rust test harness can print its own prefix on the same line with capture disabled. The affected tests now locate the marker within the line. The first focused run exposed legacy media-probe normalization in the test baseline. The tests now normalize the fixture before comparing persisted state. All nine selected VCS binaries passed in `focused-vcs-retry.log`.
- The 16-bit image provider now retains canonical precision. Its older test expected rejection. Updated the test to require the retained 16-bit source depth.
- Additional audio tests used amplitudes that reached the master limiter. Reduced their fixture levels so the gain-ratio assertions measure the intended behavior.
- The preview benchmark expected CPU-sized pixels from a GPU-backed frame. The implementation deliberately retains the native texture dimensions for GPU presentation. The benchmark needs a separate GPU presentation contract before its output-size assertion can qualify that path.
- Video streaming tests reported timestamp mismatches, and several rendered golden fixtures drifted. The causes remain unconfirmed. Golden references were preserved.
- The VCS timebase migration test reported no ambiguous rates for a 17.5 fps fixture. The canonicalization and load-repair paths derive timebases before migration. Whether the fixture represents an actual legacy snapshot remains unresolved.
- A second workspace-wide recheck encountered invalid Rust metadata in the shared build directory. The focused rechecks use a separate workspace-local target. The original errors remain in the recheck build logs.

The development server is available at `http://localhost:3001` while its process is running. The desktop window can be refreshed after the page is ready. A stopped development server still requires restarting the normal development command.

## Focused verification

The isolated rechecks passed for MDS, both audio test binaries, the decoder color tests, the selected transition and compositing tests, the VCS durability and deletion tests, and the engine transition-order test. See `focused-exits.tsv` and the individual logs. The initial VCS recheck failed before the media fixture adjustment. These rechecks do not establish a clean full-workspace pass.

The [change manifest](change-manifest.csv) compares files with the initial inventory. Changes can include automatically updated lockfiles. The [focused runner](run-focused.ps1) reproduces the selected rechecks using a separate build directory. Run the ledger generators in this order after refreshing evidence

```powershell
python docs/final-engineering-investigation-2027-01-02/summarize-tests.py
python docs/final-engineering-investigation-2027-01-02/build-ledger.py
python docs/final-engineering-investigation-2027-01-02/append-test-ledger.py
```
