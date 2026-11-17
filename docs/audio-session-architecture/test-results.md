# Gate 2 -- Test Results

**Date:** 2026-11-15 . **Scope:** crates `octavius-audio-session` (new) + incumbent persistence crates. Exact commands listed.

## 1. New Gate-2 test suite (`rust/engine/crates/octavius-audio-session/tests/gate2.rs`) + timebase unit tests

Command: `cargo test -p octavius-audio-session` (crates workspace, debug)

```
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; finished in 0.01s   (timebase unit)
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; finished in 0.20s  (gate2 integration)
```

Mapping to the required 15:

| # | Required | Test(s) / status |
| --- | --- | --- |
| 1 | Project save/load round-trip | `project_roundtrip_through_file_save_and_load` OK |
| 2 | Audio-session save/load round-trip | `audio_session_roundtrip_is_fingerprint_stable` (two-generation too) OK |
| 3 | Stable track and clip identities | `track_and_clip_identities_survive_roundtrip` OK |
| 4 | Stable media references | `media_references_survive_and_report_issues` OK (row missing and nativePath missing, both reported by name) |
| 5 | Linked audio/video relationships | `av_pairing_and_clip_linking_survive_roundtrip` OK |
| 6 | Exact frame/sample conversions | `frame_sample_conversions_are_exact_at_48k` + `timebase::tests::*` (7 unit tests: 25/30/29.97/24000-1001 rates, floor frame rule, clamp rules, fade bounds, one-hour no-drift) OK |
| 7 | Clip gain and fade persistence | `clip_gain_and_fades_persist_exactly` OK |
| 8 | Processor identity and parameter persistence | `processor_identity_and_params_persist_and_resolve` (params JSON through file IO then straight into `NerAudioProcessor`; asserts `id`, params, enabled, chain resolution) OK |
| 9 | Preset compatibility | `preset_save_apply_cycle_is_param_exact` (preset == params JSON; save/restore into fresh adapter; every param equal) OK |
| 10 | Automation lane reference preservation | `automation_lane_references_survive_roundtrip` (registry equality + `keyframe_ids` equality + two-generation) OK |
| 11 | Missing media and missing processor recovery | `missing_processor_is_reported_not_fatal`, `missing_media_reports_and_never_silently_substitutes` OK |
| 12 | Backward-compatible project loading | `bare_and_legacy_envelope_both_load` OK |
| 13 | Unknown fields and future schema versions | `unknown_fields_are_load_time_lenient_and_too_new_fails_loudly` OK |
| 14 | Corruption handling | `corrupt_files_error_out_without_panicking` (truncated, garbage, wrong types) OK |
| 15 | No unintended modification of video project state | `audio_mutations_do_not_touch_video_state` (audio edit moves only audio fingerprint; video edit moves only video fingerprint) OK |

Extras: `session_view_reports_expected_counts`.

## 2. Incumbent persistence regression suites -- re-run, all green

Command: `cargo test -p octavius-app persistence --release` (rust/engine workspace)

Evidence from this Gate's run:

```
round_trip_preserves_audio_effects_with_full_parameters_and_bypass ... ok
round_trip_through_json_preserves_project ... ok
schema_mismatch_rejects_load ... ok
value_hydrate_accepts_the_legacy_envelope ... ok
value_hydrate_rejects_garbage_loudly ... ok
legacy_envelope_still_loads ... ok
missing_file_returns_useful_error ... ok
saved_file_is_a_bare_ts_shaped_project ... ok
+ storage_readback_tests ... ok
```

## 3. Vendored workspace re-check after adding the crate

`cargo check --workspace` -- exit 0.

## 4. What these tests do NOT prove (honest limits)

1. **Only the integration layer is exercised** -- real asset binaries were not decoded; media existence is identity-level only.
2. **Native-playback parity** is Gate 3 territory; these are persistence/ownership proofs.
3. **Snapshot-boundary sample rounding harmonization** is explicitly deferred (see timebase-contract.md, "Where the numbers are actually used today").
4. **Video project serialize/fidelity** -- video fingerprint inequality across edits proves the fingerprint notices changes; full video semantic review is a Gate 7/8 audit.
5. **The `unreferenced extra top-level keys dropped on re-save`** behavior is documented as a known limit, not fixed (see migration-report.md, "Risks recorded, not fixed").
6. `cargo test --workspace` across all of crates/ -- not run (not required by this Gate; Gate 1's targeted records stand).

## 5. Playback/UI/DSP/video confirmation

No code changes to: `octavius-playback`, video engine code, the export pipeline's DSP, the React UI, the Tauri command surface. The only modified file anywhere in tracked trees for Gate 2 is `rust/engine/Cargo.toml` (workspace member list) and the new `rust/engine/crates/octavius-audio-session/` directory + new `docs/audio-session-architecture/` docs.
