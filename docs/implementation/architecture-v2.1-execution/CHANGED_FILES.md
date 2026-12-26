# Changed files

Compared with the protected prechange patches and untracked source copies. Existing modifications in these files were retained. This lists files whose content differs from the baseline.

## Tracked source

- `apps/desktop/src-tauri/Cargo.toml`
- `apps/desktop/src-tauri/src/commands/audio.rs`
- `apps/desktop/src-tauri/src/commands/audio_lab.rs`
- `apps/desktop/src-tauri/src/commands/export.rs`
- `apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs`
- `apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs`
- `apps/desktop/src-tauri/src/preview_render/worker.rs`
- `apps/desktop/src-tauri/src/resource_governor.rs`
- `apps/desktop/src-tauri/src/resource_telemetry.rs`
- `apps/desktop/src-tauri/src/resource_telemetry_platform.rs`
- `apps/desktop/src-tauri/src/tests/audio_waveform_tests.rs`
- `apps/editor-ui/src/features/editor/bridge/native-gesture-batch.ts`
- `apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts`
- `apps/editor-ui/src/features/editor/engine/effect-param-coalescer.ts`
- `apps/editor-ui/src/features/editor/engine/engine-provider.tsx`
- `apps/editor-ui/src/features/editor/panels/audio-lab/AudioLabWrapper.tsx`
- `apps/editor-ui/src/features/editor/panels/components/keyframe-timeline-lane.tsx`
- `apps/editor-ui/src/features/editor/panels/components/text-section.tsx`
- `apps/editor-ui/src/features/editor/panels/subtitle-edit-panel.tsx`
- `apps/editor-ui/src/features/editor/panels/text-properties-panel.tsx`
- `apps/editor-ui/src/features/editor/panels/video-scopes-panel/part_01.tsx`
- `apps/editor-ui/src/features/editor/store/use-keyframe-store.ts`
- `apps/editor-ui/src/features/editor/timeline/timeline-drag-session.ts`
- `apps/editor-ui/src/features/editor/timeline/timeline-trim-handler.ts`
- `apps/editor-ui/src/hooks/use-pointer-drag-types.ts`
- `apps/editor-ui/src/hooks/use-pointer-drag.ts`
- `apps/editor-ui/tests/effect-param-coalescer.test.ts`
- `apps/editor-ui/tests/native-gesture-batch.test.ts`
- `apps/editor-ui/tests/timeline-drag-session-contract.test.ts`
- `rust/engine/crates/octavius-playback/src/audio_session.rs`
- `rust/engine/crates/octavius-playback/src/frame_cache.rs`
- `rust/engine/crates/octavius-playback/src/lib.rs`
- `rust/engine/crates/octavius-playback/src/pcm_ring.rs`
- `rust/export/crates/audio/src/analysis/mod.rs`
- `rust/export/crates/audio/src/lib.rs`
- `rust/export/crates/decoder/src/audio_provider.rs`
- `rust/export/crates/decoder/src/gstreamer_provider.rs`
- `rust/export/crates/decoder/src/streaming/windows.rs`
- `rust/export/crates/decoder/src/video_provider.rs`
- `rust/export/crates/evaluation/src/clip_eval.rs`
- `rust/export/crates/evaluation/src/clip_eval/compositing.rs`
- `rust/export/crates/evaluation/src/interval_index.rs`
- `rust/export/crates/evaluation/src/lib.rs`
- `rust/export/crates/evaluation/src/text_renderer/font_store.rs`
- `rust/export/crates/evaluation/src/text_renderer/skia_paint.rs`
- `rust/export/crates/evaluation/src/types/compositing.rs`
- `rust/export/crates/evaluation/src/types/frame.rs`
- `rust/export/crates/gpu/src/executor/core.rs`
- `rust/export/crates/gpu/src/executor/media.rs`
- `rust/export/crates/gpu/src/readback_ring.rs`
- `rust/export/crates/protocol/src/resource_pressure.rs`
- `rust/export/crates/runtime/src/pipeline.rs`
- `rust/vendor/cpal/src/host/wasapi/stream.rs`

## Untracked source

- `apps/desktop/src-tauri/src/commands/waveform_store.rs (added)`
- `apps/editor-ui/tests/timeline-trim-lifecycle.test.ts (added)`
- `rust/engine/crates/octavius-playback/src/device_clock.rs (added)`
- `rust/engine/crates/octavius-playback/src/device_resampler.rs (added)`
- `rust/export/crates/audio/src/analysis/channel_waveform.rs (added)`
- `rust/export/crates/evaluation/src/clip_cache.rs (added)`
- `rust/export/crates/evaluation/src/dependency_view.rs (added)`

## Implementation journal artifacts

- `docs/implementation/architecture-v2.1-execution/BLOCKERS.md`
- `docs/implementation/architecture-v2.1-execution/CHANGELOG.md`
- `docs/implementation/architecture-v2.1-execution/IMPLEMENTATION_STATUS.md`
- `docs/implementation/architecture-v2.1-execution/phase1-channel-tests.log`
- `docs/implementation/architecture-v2.1-execution/phase1-decoder-policy-recheck.log`
- `docs/implementation/architecture-v2.1-execution/phase1-decoder-policy.log`
- `docs/implementation/architecture-v2.1-execution/phase1-integrated-audio.log`
- `docs/implementation/architecture-v2.1-execution/phase1-integrated-shell.log`
- `docs/implementation/architecture-v2.1-execution/phase1-shell-check.log`
- `docs/implementation/architecture-v2.1-execution/phase1-shell-recheck.log`
- `docs/implementation/architecture-v2.1-execution/phase1-store-final.log`
- `docs/implementation/architecture-v2.1-execution/phase1-store-recheck.log`
- `docs/implementation/architecture-v2.1-execution/phase1-stream-diagnose.log`
- `docs/implementation/architecture-v2.1-execution/phase1-stream-geometry-final.log`
- `docs/implementation/architecture-v2.1-execution/phase1-stream-metrics.log`
- `docs/implementation/architecture-v2.1-execution/phase1-stream-metrics.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase1-stream-sample-trim.log`
- `docs/implementation/architecture-v2.1-execution/phase1-stream-selection.log`
- `docs/implementation/architecture-v2.1-execution/phase1-ui-typecheck.log`
- `docs/implementation/architecture-v2.1-execution/phase1-waveform-integration-final.log`
- `docs/implementation/architecture-v2.1-execution/phase1-waveform-integration-final.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase1-waveform-store.log`
- `docs/implementation/architecture-v2.1-execution/phase2-clock-contract.log`
- `docs/implementation/architecture-v2.1-execution/phase2-clock-format.log`
- `docs/implementation/architecture-v2.1-execution/phase2-clock-recheck.log`
- `docs/implementation/architecture-v2.1-execution/phase2-device-clock-final.log`
- `docs/implementation/architecture-v2.1-execution/phase2-device-clock-final.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase2-device-clock-integration.log`
- `docs/implementation/architecture-v2.1-execution/phase2-device-clock-integration.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase2-device-clock.log`
- `docs/implementation/architecture-v2.1-execution/phase2-device-filter.log`
- `docs/implementation/architecture-v2.1-execution/phase2-device-filter.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase2-device-resampler-recheck.log`
- `docs/implementation/architecture-v2.1-execution/phase2-device-resampler.log`
- `docs/implementation/architecture-v2.1-execution/phase2-ring-rates.log`
- `docs/implementation/architecture-v2.1-execution/phase3-drag-contract.log`
- `docs/implementation/architecture-v2.1-execution/phase3-drag-final.log`
- `docs/implementation/architecture-v2.1-execution/phase3-effect-gesture.log`
- `docs/implementation/architecture-v2.1-execution/phase3-gesture-reconciliation.log`
- `docs/implementation/architecture-v2.1-execution/phase3-gesture-reconciliation.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase3-keyframe-cancel.log`
- `docs/implementation/architecture-v2.1-execution/phase3-text-typecheck.log`
- `docs/implementation/architecture-v2.1-execution/phase3-trim-lifecycle.log`
- `docs/implementation/architecture-v2.1-execution/phase3-trim-typecheck.log`
- `docs/implementation/architecture-v2.1-execution/phase4-index-contracts.log`
- `docs/implementation/architecture-v2.1-execution/phase4-index-recheck.log`
- `docs/implementation/architecture-v2.1-execution/phase4-membership-final.log`
- `docs/implementation/architecture-v2.1-execution/phase4-membership-final.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase4-membership-random.log`
- `docs/implementation/architecture-v2.1-execution/phase4-membership-random.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase4-membership-recheck.log`
- `docs/implementation/architecture-v2.1-execution/phase4-membership-recheck.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase4-transition-recheck.log`
- `docs/implementation/architecture-v2.1-execution/phase5-cache-final.log`
- `docs/implementation/architecture-v2.1-execution/phase5-dependency-cache.log`
- `docs/implementation/architecture-v2.1-execution/phase5-expanded-dependencies.log`
- `docs/implementation/architecture-v2.1-execution/phase5-expanded-dependencies.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase5-new-files-format.log`
- `docs/implementation/architecture-v2.1-execution/phase7-warm-build.log`
- `docs/implementation/architecture-v2.1-execution/phase7-warm-build.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase7-warm-test.log`
- `docs/implementation/architecture-v2.1-execution/phase7-warm-test.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase8-export-cancel.log`
- `docs/implementation/architecture-v2.1-execution/phase8-export-cancel.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase9-app-build.log`
- `docs/implementation/architecture-v2.1-execution/phase9-app-final.log`
- `docs/implementation/architecture-v2.1-execution/phase9-app-final.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase9-app-membership-final.log`
- `docs/implementation/architecture-v2.1-execution/phase9-app-membership-final.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase9-final-typecheck-retry.log`
- `docs/implementation/architecture-v2.1-execution/phase9-final-typecheck.log`
- `docs/implementation/architecture-v2.1-execution/phase9-panel-types.log`
- `docs/implementation/architecture-v2.1-execution/phase9-panel-types.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase9-selector-typecheck.log`
- `docs/implementation/architecture-v2.1-execution/phase9-shell-final.log`
- `docs/implementation/architecture-v2.1-execution/phase9-types-final.log`
- `docs/implementation/architecture-v2.1-execution/phase9-types-final.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase9-ui-typecheck.log`
- `docs/implementation/architecture-v2.1-execution/QUALIFICATION.md`
- `docs/implementation/architecture-v2.1-execution/TEST_EXECUTION_LOG.md`
- `docs/implementation/architecture-v2.1-execution/VERIFICATION_SUMMARY.md`
- `docs/implementation/architecture-v2.1-execution/CHANGED_FILES.md`


## Correctness and resource ownership closure

Closure source files follow. Existing dirty content was preserved; these paths may also contain earlier changes. Evidence logs and the seven journal files were appended or added separately.

| Path | Closure change |
|---|---|
| `apps/desktop/src-tauri/src/app.rs` | Register fenced batch command |
| `apps/desktop/src-tauri/src/commands/audio_lab.rs` | Probe and reserve estimated Audio Lab working set |
| `apps/desktop/src-tauri/src/commands/dispatch.rs` | Expose fenced batch under Store lock |
| `apps/desktop/src-tauri/src/commands/export.rs` | Hold admission through export execution |
| `apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts` | Track dispatch receipts and guarded reconciliation |
| `apps/editor-ui/src/features/editor/bridge/native-authority-hydrate.ts` | Guard canonical projection application |
| `apps/editor-ui/src/features/editor/bridge/native-content-driver.ts` | Fenced batch and receipt recovery |
| `apps/editor-ui/src/features/editor/bridge/project-switch.ts` | Project generation barrier |
| `apps/editor-ui/src/features/editor/bridge/native-projection-commit.ts` | Submit scoped batch |
| `apps/editor-ui/src/features/editor/bridge/native-projection-transactions.ts` | Coordinate draft identities and canonical reads |
| `apps/editor-ui/src/features/editor/curves/use-curve-staging.ts` | Scoped curve draft and commit |
| `apps/editor-ui/src/features/editor/timeline/timeline-drag-session.ts` | Scoped drag, linked moves and overwrite |
| `apps/editor-ui/src/features/editor/timeline/timeline-trim-handler.ts` | Scoped trim and ripple draft |
| `apps/editor-ui/src/features/editor/panels/components/text-section.tsx` | Use shared IME lifecycle |
| `apps/editor-ui/src/features/editor/panels/utils/text-composition.ts` | Buffer and deduplicate composition |
| `apps/editor-ui/tests/fenced-dispatch-contract.test.ts` | Update dispatch contract regression |
| `apps/editor-ui/tests/timeline-drag-session-contract.test.ts` | Update drag contract regression |
| `apps/editor-ui/tests/native-projection-transactions.test.ts` | Deterministic overlapping and stale receipt tests |
| `apps/editor-ui/tests/text-composition.test.ts` | IME lifecycle regression tests |
| `rust/engine/crates/octavius-app/src/dispatch_fenced.rs` | Atomic idempotent batch and history tests |
| `rust/engine/crates/octavius-audio-lab-core/src/lib.rs` | Expose bounded work estimate |
| `rust/engine/crates/octavius-audio-lab-core/src/work_budget.rs` | Checked geometry-based estimate and tests |
| `rust/engine/crates/octavius-playback/src/audio_session.rs` | Callback source safety guard |
| `rust/export/crates/audio/src/lib.rs` | Audio decode geometry probe |
| `rust/export/crates/evaluation/src/interval_index.rs` | Structural validation and differential tests |
| `rust/export/crates/evaluation/src/lib.rs` | Evaluation session integration |
| `rust/export/crates/evaluation/src/clip_cache.rs` | Bounded dependency input reuse; preexisting untracked file |
| `rust/export/crates/protocol/src/resource_pressure.rs` | Aggregate and foreground reservation accounting |
| `rust/export/crates/runtime/src/job.rs` | Reuse evaluation session during export |
| `rust/export/crates/runtime/src/pipeline.rs` | Carry evaluation session through canonical pipeline |

## Integrated closure evidence inventory

Additional command metadata, logs and resource samples are listed below. Historical records, including failed attempts, remain in place. Some log files are ignored by Git and must be included explicitly in evidence handoffs.

- `docs/implementation/architecture-v2.1-execution/phase10-background-admission.json`
- `docs/implementation/architecture-v2.1-execution/phase10-background-admission.log`
- `docs/implementation/architecture-v2.1-execution/phase10-evaluation-oracle.json`
- `docs/implementation/architecture-v2.1-execution/phase10-evaluation-oracle.log`
- `docs/implementation/architecture-v2.1-execution/phase10-existing-ui.json`
- `docs/implementation/architecture-v2.1-execution/phase10-existing-ui.log`
- `docs/implementation/architecture-v2.1-execution/phase10-playback-structural.json`
- `docs/implementation/architecture-v2.1-execution/phase10-playback-structural.log`
- `docs/implementation/architecture-v2.1-execution/phase10-ui-typecheck-initial.json`
- `docs/implementation/architecture-v2.1-execution/phase10-ui-typecheck-initial.log`
- `docs/implementation/architecture-v2.1-execution/phase11-desktop-debug.json`
- `docs/implementation/architecture-v2.1-execution/phase11-desktop-debug.log`
- `docs/implementation/architecture-v2.1-execution/phase11-ui-transaction.json`
- `docs/implementation/architecture-v2.1-execution/phase11-ui-transaction.log`
- `docs/implementation/architecture-v2.1-execution/phase12-desktop-batch.json`
- `docs/implementation/architecture-v2.1-execution/phase12-desktop-batch.log`
- `docs/implementation/architecture-v2.1-execution/phase12-native-batch.json`
- `docs/implementation/architecture-v2.1-execution/phase12-native-batch.log`
- `docs/implementation/architecture-v2.1-execution/phase13-lab-budget.json`
- `docs/implementation/architecture-v2.1-execution/phase13-lab-budget.log`
- `docs/implementation/architecture-v2.1-execution/phase13-ui-typecheck.json`
- `docs/implementation/architecture-v2.1-execution/phase13-ui-typecheck.log`
- `docs/implementation/architecture-v2.1-execution/phase14-desktop-final.json`
- `docs/implementation/architecture-v2.1-execution/phase14-desktop-final.log`
- `docs/implementation/architecture-v2.1-execution/phase14-device-resampler.json`
- `docs/implementation/architecture-v2.1-execution/phase14-device-resampler.log`
- `docs/implementation/architecture-v2.1-execution/phase15-desktop-retry.json`
- `docs/implementation/architecture-v2.1-execution/phase15-desktop-retry.log`
- `docs/implementation/architecture-v2.1-execution/phase15-ui-transaction.json`
- `docs/implementation/architecture-v2.1-execution/phase15-ui-transaction.log`
- `docs/implementation/architecture-v2.1-execution/phase16-desktop-recovery.json`
- `docs/implementation/architecture-v2.1-execution/phase16-desktop-recovery.log`
- `docs/implementation/architecture-v2.1-execution/phase16-ui-recovery.json`
- `docs/implementation/architecture-v2.1-execution/phase16-ui-recovery.log`
- `docs/implementation/architecture-v2.1-execution/phase16-ui-typecheck.json`
- `docs/implementation/architecture-v2.1-execution/phase16-ui-typecheck.log`
- `docs/implementation/architecture-v2.1-execution/phase17-callback-safety.json`
- `docs/implementation/architecture-v2.1-execution/phase17-callback-safety.log`
- `docs/implementation/architecture-v2.1-execution/phase17-device-resampler.json`
- `docs/implementation/architecture-v2.1-execution/phase17-device-resampler.log`
- `docs/implementation/architecture-v2.1-execution/phase17-evaluation.json`
- `docs/implementation/architecture-v2.1-execution/phase17-evaluation.log`
- `docs/implementation/architecture-v2.1-execution/phase17-protocol.json`
- `docs/implementation/architecture-v2.1-execution/phase17-protocol.log`
- `docs/implementation/architecture-v2.1-execution/phase18-desktop-final.json`
- `docs/implementation/architecture-v2.1-execution/phase18-desktop-final.log`
- `docs/implementation/architecture-v2.1-execution/phase18-diff-check.json`
- `docs/implementation/architecture-v2.1-execution/phase18-diff-check.log`
- `docs/implementation/architecture-v2.1-execution/phase18-evaluation.json`
- `docs/implementation/architecture-v2.1-execution/phase18-evaluation.log`
- `docs/implementation/architecture-v2.1-execution/phase18-format-check.json`
- `docs/implementation/architecture-v2.1-execution/phase18-format-check.log`
- `docs/implementation/architecture-v2.1-execution/phase19-ui-contracts.json`
- `docs/implementation/architecture-v2.1-execution/phase19-ui-contracts.log`
- `docs/implementation/architecture-v2.1-execution/phase19-ui-types.json`
- `docs/implementation/architecture-v2.1-execution/phase19-ui-types.log`
- `docs/implementation/architecture-v2.1-execution/phase20-ime.json`
- `docs/implementation/architecture-v2.1-execution/phase20-ime.log`
- `docs/implementation/architecture-v2.1-execution/phase20-ui-types.json`
- `docs/implementation/architecture-v2.1-execution/phase20-ui-types.log`
- `docs/implementation/architecture-v2.1-execution/phase21-callback-safety.json`
- `docs/implementation/architecture-v2.1-execution/phase21-callback-safety.log`
- `docs/implementation/architecture-v2.1-execution/phase21-export-cancel.json`
- `docs/implementation/architecture-v2.1-execution/phase21-export-cancel.log`
- `docs/implementation/architecture-v2.1-execution/phase22-final-diff-check.json`
- `docs/implementation/architecture-v2.1-execution/phase22-final-diff-check.log`
- `docs/implementation/architecture-v2.1-execution/phase22-preservation.json`
- `docs/implementation/architecture-v2.1-execution/phase22-preservation.log`

### Desktop integration probe

- `apps/editor-ui/tests/integration/desktop-lifecycle-probe.tsx`
- `apps/editor-ui/tests/native-store-integration.test.ts`
- `rust/engine/crates/octavius-app/examples/editor_bridge_probe.rs`
- `rust/export/crates/runtime/src/export_lifecycle_tests.rs`

### Follow-up evidence

The following logs record the integrated correctness follow-up, including failed attempts.

- `docs/implementation/architecture-v2.1-execution/phase23-isolated-desktop-build.log`
- `docs/implementation/architecture-v2.1-execution/phase23-route-initial.log`
- `docs/implementation/architecture-v2.1-execution/phase23-route-retry-initial-error.log`
- `docs/implementation/architecture-v2.1-execution/phase23-route-retry-warnings.log`
- `docs/implementation/architecture-v2.1-execution/phase23-route-retry.log`
- `docs/implementation/architecture-v2.1-execution/phase23-store-integration-epoch.log`
- `docs/implementation/architecture-v2.1-execution/phase23-store-integration-final.log`
- `docs/implementation/architecture-v2.1-execution/phase23-store-integration-initial.log`
- `docs/implementation/architecture-v2.1-execution/phase23-store-integration-recheck.log`
- `docs/implementation/architecture-v2.1-execution/phase23-store-probe-build.log`
- `docs/implementation/architecture-v2.1-execution/phase23-ui-typecheck-final.log`
- `docs/implementation/architecture-v2.1-execution/phase23-ui-typecheck.log`
- `docs/implementation/architecture-v2.1-execution/phase24-export-reservation-final.log`
- `docs/implementation/architecture-v2.1-execution/phase24-export-reservation-initial.log`
- `docs/implementation/architecture-v2.1-execution/phase24-export-reservation-recheck.log`
- `docs/implementation/architecture-v2.1-execution/phase25-preservation.log`
- `docs/implementation/architecture-v2.1-execution/phase25-candidate-and-snapshot.log`
