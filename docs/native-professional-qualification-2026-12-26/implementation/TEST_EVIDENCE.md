# Test evidence

## SAVE-001

- `git diff --check -- apps/desktop/src-tauri/src/state/core.rs apps/desktop/src-tauri/src/commands/project.rs apps/desktop/src-tauri/src/commands/vcs.rs apps/desktop/src-tauri/src/commands/dispatch.rs` passed.
- `cargo check --manifest-path apps/desktop/src-tauri/Cargo.toml --locked --offline` failed with exit 101 because browser-runtime/chrome.exe is missing. See save-cargo-check.log in the baseline directory.
- With `OCTAVIUS_SKIP_BROWSER_VERIFY=1`, the same command passed with 17 library warnings. This is compile-only evidence. The browser runtime and release gate remain unverified. See save-cargo-check-compile-only.log.
- Focused test execution is pending. See save-tests.log in the baseline directory.

## Subsequent checks

- `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib save_ownership_tests --locked --offline` with the browser compile-only bypass passed 3/3 after the latest Save and F1 edits. Log save-tests-final.log.
- Editor UI `node node_modules/typescript/bin/tsc --noEmit --incremental false` passed. Log f1-tsc.log.
- Editor UI `node --import tsx --test tests/edit-batch-ownership.test.ts` passed 6/6. The logged consumer exception is deliberately injected. Log f1-ts-tests.log.
- The replacement and native receipt tests are recorded separately when complete.

## Subsequent results

- SAVE-001: desktop save_ownership_tests passed 3/3 and project_replacement_invalidates_dialog_tokens passed with the browser compile-only bypass. Logs save-tests-final.log and save-replacement-test.log in the baseline directory.
- BATCH-001: native batch_status_is_bound_to_original_payload_and_fence passed. Log f1-native-test.log in the baseline directory.
- B6: desktop library nested_import_failure_restores_outer_checkpoint_without_history passed 1/1 with the browser compile-only bypass. Log b6-rollback-test.log in the baseline directory.
- TIME-001: cargo test --manifest-path rust/export/Cargo.toml -p ner-evaluation --no-default-features --lib partial_ --locked --offline passed 4/4. Editor UI node --import tsx --test tests/time-remap-integration.test.ts passed 4/4. Logs time-remap-rust.log and time-remap-ts-final.log in the baseline directory.
- TIME-002: cargo test --manifest-path rust/engine/Cargo.toml -p octavius-app --lib resolve_overwrite --locked --offline passed 5/5. Log $env:TEMP/octavius-overwrite-rust.log.
- TIME-002: editor UI node --import tsx --test tests/timeline-overwrite.test.ts tests/timeline-overwrite-keyframes.test.ts passed 13/13. TypeScript node node_modules/typescript/bin/tsc --noEmit --incremental false passed. Logs $env:TEMP/octavius-overwrite-ts.log and $env:TEMP/octavius-overwrite-tsc.log.

## Export boundary checks

- EXPORT-001: cargo test --manifest-path rust/export/Cargo.toml -p ner-muxer --lib canonical_pcm_depth_reaches_encoder_arguments --locked --offline passed 1/1. Log %TEMP%/octavius-pcm-depth.log. This proves argument selection, not decoded sample fidelity.
- EXPORT-002: cargo test --manifest-path rust/export/Cargo.toml -p ner-runtime --lib sequence_publication_tests --locked --offline passed 1/1. Log %TEMP%/octavius-sequence-test.log. The fixture verifies collision preflight and preservation of unrelated files.
- FRAME-001: cargo test --manifest-path rust/export/Cargo.toml -p ner-runtime --lib export_provider_preserves_source_geometry_beyond_preview_cap --locked --offline passed 1/1. Log %TEMP%/octavius-export-geometry.log. The fixture verifies the actual decoded dimensions and byte count.

## Additional focused checks

- FRAME-002: cargo test --manifest-path rust/engine/Cargo.toml -p octavius-playback --lib high_depth_peek_is_converted_before_sdr_presentation --locked --offline passed 1/1. Log %TEMP%/octavius-high-depth-preview.log.
- FRAME-003: cargo test --manifest-path rust/export/Cargo.toml -p ner-decoder --lib precision_tests --locked --offline passed 2/2. Log %TEMP%/octavius-still-precision.log.
- AUDIO-001: cargo test --manifest-path rust/export/Cargo.toml -p ner-audio --lib stereo_balance_is_continuous_at_center --locked --offline passed 1/1. Log %TEMP%/octavius-pan.log.
- EXPORT-003: cargo test --manifest-path rust/export/Cargo.toml -p ner-muxer --lib hevc_rejects_h264_profile_and_level_before_encoding --locked --offline passed 1/1. Log %TEMP%/octavius-profile.log. Editor UI tsc passed, log %TEMP%/octavius-export-panel-tsc.log.
- EXPORT-002: cargo test --manifest-path rust/export/Cargo.toml -p ner-muxer --lib sequence_finish_success_and_failure_cleanup --locked --offline passed 1/1. The first compile failed on String to anyhow conversion, corrected with Error::msg. Log %TEMP%/octavius-sequence-muxer-final.log.
- Runtime sequence_publication_tests and sequence_export_writes_exact_frame_count passed 1/1 each. Logs %TEMP%/octavius-sequence-final.log and octavius-sequence-integration.log. The latter independently reopens frame zero.

## Source edit and resource admission

- Editor UI `node --import tsx --test tests/source-monitor-contract.test.ts tests/editor-dispatch-authority.test.ts tests/auto-cut-ownership.test.ts tests/timeline-native-authority-contract.test.ts` passed 21/21. `node node_modules/typescript/bin/tsc --noEmit --incremental false` passed. Logs %TEMP%/octavius-source-edit-tests.log and octavius-source-edit-tsc.log.
- `cargo test --manifest-path rust/export/Cargo.toml -p ner-protocol overlapping_reservations_cannot_both_claim_the_same_headroom --locked --offline` passed 1/1. Two threads claim 60 MiB against 700/768 MiB, with the permit held until both decisions return. No large allocation is made. Log %TEMP%/octavius-admission-test.log.
- `cargo check --manifest-path rust/export/Cargo.toml -p ner-protocol -p ner-renderer -p ner-audio -p ner-mask-intel --locked --offline` passed. Log %TEMP%/octavius-resource-check.log. No physical memory or GPU limit is established.

## VCS, projection, tracks and relink

- `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib replacement_rejects_stale_edits_and_failed_writes --locked --offline` passed 1/1 with OCTAVIUS_SKIP_BROWSER_VERIFY=1. Log %TEMP%/octavius-vcs-fence-test.log.
- Editor UI `node --import tsx --test tests/timeline-native-authority-contract.test.ts tests/projection-base-fence.test.ts tests/editor-dispatch-authority.test.ts` passed 10/10 after correcting a direct web-store dispatch. Log %TEMP%/octavius-track-tests-fixed.log.
- Editor UI `node --import tsx --test tests/media-relink-f09.test.ts` passed 6/6 using injected preparation and submission. Log %TEMP%/octavius-relink-test.log. Editor UI `node node_modules/typescript/bin/tsc --noEmit --incremental false` passed, log octavius-relink-tsc.log.
- Desktop `cargo check --manifest-path apps/desktop/src-tauri/Cargo.toml --lib --locked --offline` passed with OCTAVIUS_SKIP_BROWSER_VERIFY=1. Log %TEMP%/octavius-desktop-relink-check.log. The pinned browser remains unverified.

## Media follow-up and frame identity

- Editor UI `node --import tsx --test tests/media-project-reconciliation.test.ts tests/media-reconciliation-idempotency.test.ts tests/media-relink-f09.test.ts` passed 27/27. `node node_modules/typescript/bin/tsc --noEmit --incremental false` passed. Logs %TEMP%/octavius-media-final-tests.log and octavius-media-final-tsc-fixed.log.
- `cargo test --manifest-path rust/engine/Cargo.toml -p octavius-app --lib relink_row_asset_and_clip_share_one_undo_boundary --locked --offline` passed 1/1. Log %TEMP%/octavius-native-relink-test.log.
- `cargo check --manifest-path apps/desktop/src-tauri/Cargo.toml --lib --locked --offline` passed with OCTAVIUS_SKIP_BROWSER_VERIFY=1. Log %TEMP%/octavius-desktop-media-final-check.log.
- `cargo test --manifest-path rust/export/Cargo.toml -p ner-decoder --lib late_live_frame_cannot_poison_exact_request_memo --locked --offline` passed 1/1. Log %TEMP%/octavius-live-memo-test.log.
- The same cargo command with filter `canonical_` passed 9/9 before the source-stat follow-up. Log %TEMP%/octavius-canonical-final-test.log.
- The same cargo command with filter `canonical_repeated_and_backward_requests_match_fresh_decode` passed 1/1 after the follow-up. A generated 64x36 10-bit FFV1 source exercises repeated, forward, backward and changed-source requests. Log %TEMP%/octavius-canonical-source-final.log.

## Split animation and fades

- `cargo test --manifest-path rust/engine/Cargo.toml -p octavius-core --lib split_ --locked --offline` passed 16/16 before the final keyframe-ID projection check. The first run failed because an existing test counted only authored keys. The test now checks authored IDs separately from generated boundary keys. Final repeat log %TEMP%/octavius-split-ownership-rust.log.
- Editor UI `node --import tsx --test tests/split-fade-ownership.test.ts tests/timeline-overwrite.test.ts` passed 12/12 before the keyframe-ID projection follow-up. The focused split test passed 2/2 and TypeScript checking passed in %TEMP%/octavius-split-ownership-ts.log and %TEMP%/octavius-split-ownership-tsc.log.
- Fixtures cover linear opacity and speed, a 125 ms integrated split boundary, unsupported curve rejection and fade ownership. Physical PCM and nonlinear subdivision remain unverified.

## Overwrite animation and fade ownership

- TIME-004 and AUDIO-003 retain sampled linear/held animation at overwrite boundaries and preserve outer fades. Cuts inside fades, unsupported curve subdivisions and partial animated-speed overwrites are rejected before mutation.
- Native `cargo test --manifest-path rust/engine/Cargo.toml -p octavius-core --lib --locked --offline` passed 356/356 after the corrections. Log %TEMP%/octavius-core-final-all.log. The focused overwrite run passed 24/24 in octavius-overwrite-final-rust2.log.
- Editor UI `node --import tsx --test tests/timeline-overwrite.test.ts tests/split-fade-ownership.test.ts` passed 14/14 and `tsc --noEmit --incremental false` passed. Logs %TEMP%/octavius-overwrite-final-ts.log and octavius-overwrite-final-tsc.log.
- The native sample test compares retained opacity values at matching original clip-local positions. Actual PCM, complex curves and animated-speed overwrite remain unverified or unsupported.

## Qualification follow-up

- Editor UI `node --import tsx --test tests/agent-task-ownership-gate.test.ts` passed 1/1 and `tsc --noEmit --incremental false` passed. Logs %TEMP%/octavius-agent-gate-test.log and octavius-agent-gate-tsc.log. Desktop `cargo check --manifest-path apps/desktop/src-tauri/Cargo.toml --lib --locked --offline` passed with OCTAVIUS_SKIP_BROWSER_VERIFY=1. Log %TEMP%/octavius-desktop-final-check.log. This is compile evidence only.

## Export promotion follow-up

- `cargo test --manifest-path rust/export/Cargo.toml -p ner-runtime --lib promotion_preserves_unrelated_backup_and_failed_destination --locked --offline` passed 1/1. Log %TEMP%/octavius-promotion-test.log. The fixture checks missing temporary output, successful replacement and an unrelated backup sentinel.

## Source format and alpha follow-up

- FORMAT-001: native source_stream_metadata tests passed 2/2 in %TEMP%/octavius-source-metadata-test.log. `python docs/native-professional-qualification-2026-12-26/verify-source-stream-metadata.py` passed 1/1 in octavius-source-metadata-real.log using generated RGB8, RGB16 and tagged 10-bit FFV1 files. ALPHA-001: `cargo test --manifest-path rust/export/Cargo.toml -p ner-decoder --lib png8_preserves_straight_alpha_in_working_frame --locked --offline` passed 1/1 in octavius-png-alpha-final.log.

## PNG alpha output qualification

- `python docs/native-professional-qualification-2026-12-26/verify-png-alpha-remediation.py` reproduces the PNG alpha export qualification. The equivalent probe and corrected verifier ran successfully in %TEMP%/octavius-alpha-export-qualification.log. Both RGBA8 and FP16 used the GPU. Independently decoded H.264 bands were within 3 code values of the linear-light reference.

Desktop library recheck after FORMAT-001 and ALPHA-001 passed with OCTAVIUS_SKIP_BROWSER_VERIFY=1. Log %TEMP%/octavius-desktop-latest-check.log. The pinned browser remains unverified.

## Video alpha qualification

- Native decoder alpha tests passed 3/3 in %TEMP%/octavius-video-alpha-unit.log. `python docs/native-professional-qualification-2026-12-26/verify-png-alpha-remediation.py --qtrle`, `--qtrle --delivery` and `--delivery` passed. Logs octavius-qtrle-alpha-qualification.log, octavius-qtrle-alpha-delivery.log and octavius-png-alpha-delivery.log. GPU pre-encoder samples and independently decoded H.264/ProRes output were checked at five bands in both profiles. Desktop library check passed with browser verification bypassed, log octavius-desktop-last-check.log.

## RENDER-001

- `OCTAVIUS_TEST_GPU=1 cargo test --manifest-path rust/engine/Cargo.toml -p octavius-playback --test transition_composition --locked --offline -- --nocapture --test-threads=1` passed for matched opaque, identical-white and transparent monitor inputs and GPU alpha probes.
- `python docs/native-professional-qualification-2026-12-26/verify-dissolve-remediation.py` passed in both profiles. It asserts one transition graph node and one GPU export frame. Independently decoded RGB [223, 0, 136] differs from linear reference [225, 1, 137] by at most 2 values. Log %TEMP%/octavius-dissolve-output-final.log.

## FORMAT-002

- `cargo test --manifest-path rust/export/Cargo.toml -p ner-decoder --lib identity_requires_rgb_layout_and_full_range --locked --offline` passed. Log %TEMP%/octavius-rgb-unit.log.
- `python docs/native-professional-qualification-2026-12-26/verify-dissolve-remediation.py --rgb8` and `--rgb16` passed in both profiles. Logs %TEMP%/octavius-rgb8-output.log and octavius-rgb16-output.log. The 16-bit fixture preserved [60001, 11003, 2005] and [4003, 14005, 58007] in canonical output. Decoded delivery differed from the linear reference by at most 3 code values.

## AUDIO-004

- `cargo test --manifest-path rust/engine/Cargo.toml -p octavius-playback --lib disabled_audio_track_is_not_mixed --locked --offline -- --test-threads=1` passed 1/1. Log %TEMP%/octavius-track-live-fixed.log.
- `python docs/native-professional-qualification-2026-12-26/verify-track-audio-remediation.py` passed. Log %TEMP%/octavius-track-export-fixed.log. Independently decoded one-second AAC RMS was 0.06237 for audible and 0 for muted and disabled audio tracks.

## AUDIO-005 and EFFECT-001

- verify-aac-origin.py and its Rust probe compare two independently decoded AAC streams at 44.1 and 48 kHz. Full and 100–300 ms native ranges match the FFmpeg references exactly. Log %TEMP%/octavius-aac-origin.log.
- Native audio library suite passed 152 tests, 1 ignored. Log %TEMP%/octavius-audio-suite-final.log.
- Desktop library cargo check passed with browser verification skipped for compilation. Log %TEMP%/octavius-desktop-final-remediation.log.
- audio-effect-chain-guard.test.ts passed 7/7, including alias hydration and insertion. UI typecheck passed.

## MASK-001/002 and TIME-005

- run-mask-native-remediation.py passed one registered Tauri IPC test. Log %TEMP%/octavius-mask-native-remediation-final.log. Timeline 2250/3250 ms resolved to source 1750/2750 ms and decoded PTS 1720/2720 ms.
- run-mask-remediation.cjs passed mounted overlay checks for clip switch, clear, removal, Escape and valid confirmation.
- Native prompt_track tests passed 2/2 with the analytical backend. Log %TEMP%/octavius-mask-suite-final.log.
- clip-speed-edit.test.ts passed 2/2. UI typecheck passed.

## MASK-003

- python docs/native-professional-qualification-2026-12-26/run-mask-native-remediation.py passed 1/1 with reverse and 200% speed assertions. Log %TEMP%/octavius-mask-native-reverse.log.
- npm --prefix apps/editor-ui run typecheck passed after the mask tracking UI changes.
## Current qualification run

The [saved evidence](qualification-evidence/) contains the strict neural tracking and native IPC results, the WASAPI loopback measurement, long AAC seek, GPU replacement, browser launch, full-length export probes, timing tests and desktop check. See [QUALIFICATION_STATUS.md](QUALIFICATION_STATUS.md) for the scope of each result and remaining release gates.
