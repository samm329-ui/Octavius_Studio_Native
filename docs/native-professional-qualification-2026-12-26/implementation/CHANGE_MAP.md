# Change map

| Defect | Files | Evidence |
| --- | --- | --- |
| SAVE-001 | apps/desktop/src-tauri/src/state/core.rs, commands/project.rs, commands/vcs.rs, commands/dispatch.rs | project.rs save_ownership_tests, existing project_io_capability_tests and ../SAVE_SWITCH_OWNERSHIP.md |
| BATCH-001 / F1 | native-content-driver.ts, dispatch-facade.ts, engine-core/store.ts, octavius-app/dispatch_fenced.rs, desktop commands/dispatch.rs | tests/edit-batch-ownership.test.ts and batch_status_is_bound_to_original_payload_and_fence |
| SAVE-001 follow-up | state/project_io_caps.rs, tests/project_io_capability_tests.rs | project_replacement_invalidates_dialog_save_tokens |
| B6 | apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs, rust/engine/crates/octavius-app/src/dispatch.rs | nested_import_failure_restores_outer_checkpoint_without_history |
| TIME-001 | rust/export/crates/evaluation/src/keyframe_eval.rs, apps/editor-ui/src/features/editor/engine/keyframe-engine/part_02.ts | Rust partial_ tests and tests/time-remap-integration.test.ts |
| TIME-002 | rust/engine/crates/octavius-core/src/timeline_ops.rs, apps/editor-ui/src/features/editor/timeline/timeline-overwrite.ts | resolve_overwrite_preserves_ordered_reverse_source_windows and tests/timeline-overwrite.test.ts |
| EXPORT-001 | rust/export/crates/protocol/src/export_config.rs, muxer/src/lib.rs, muxer/src/profiles.rs, muxer/src/rate_control.rs | canonical_pcm_depth_reaches_encoder_arguments |
| EXPORT-002 | rust/export/crates/runtime/src/pipeline.rs | sequence_publication_tests |
| FRAME-001 | rust/export/crates/runtime/src/provider_map.rs | export_provider_preserves_source_geometry_beyond_preview_cap |
| FRAME-002 | rust/engine/crates/octavius-playback/src/fast_path.rs | high_depth_peek_is_converted_before_sdr_presentation |
| FRAME-003 | rust/export/crates/decoder/src/image_provider.rs | png16_preserves_integer_samples_and_alpha, float_samples_retain_extended_values |
| AUDIO-001 | rust/export/crates/audio/src/rack/automation_helpers.rs, rust/engine/crates/octavius-playback/src/audio_session.rs | stereo_balance_is_continuous_at_center |
| EXPORT-003 | apps/editor-ui/src/features/editor/export-workspace/video-panel.tsx, rust/export/crates/muxer/src/rate_control.rs and profiles.rs | hevc_rejects_h264_profile_and_level_before_encoding |
| EXPORT-002 follow-up | rust/export/crates/muxer/src/lib.rs, rust/export/crates/runtime/src/job.rs | sequence_finish_success_and_failure_cleanup, sequence_export_writes_exact_frame_count |
| SOURCE-001 | desktop commands/source_audio.rs, source_monitor.rs, source_stream.rs, source_monitor.rs, project.rs and vcs.rs | latest_open_and_session_identity_control_ownership; desktop compile check |
| LAB-001 | desktop commands/audio_lab.rs, editor bridge/native-audio-lab-client.ts, panels/audio-lab/AudioLabPanel.tsx, AudioLabWrapper.tsx, audio-lab-ownership.ts, native dispatch_fenced.rs | tests/audio-lab-ownership.test.ts and audio_lab_asset_and_repoint_share_one_undo_boundary |
| MEDIA-001 | desktop commands/media.rs | Desktop compile check. File import registration uses the captured epoch |
| AUTO-001 | editor engine/silence-native.ts, silence-apply.ts, timeline/auto-cut-silence-panel.tsx, ai/tools/ai-tools.ts | tests/auto-cut-ownership.test.ts and timeline-native-authority-contract.test.ts |
| TRANS-001 | editor timeline/timeline.tsx and use-transition-resize.ts | timeline-native-authority-contract.test.ts |
| SOURCE-EDIT-001 | apps/editor-ui/src/features/editor/panels/source-monitor/source-edit.ts, tests/source-monitor-contract.test.ts, tests/editor-dispatch-authority.test.ts | Focused source and authority tests |
| OAMR-001 | rust/export/crates/protocol/src/resource_pressure.rs, renderer/src/types.rs, audio/src/lib.rs, mask-intel/src/cache.rs | overlapping_reservations_cannot_both_claim_the_same_headroom |
| SAVE-002 | apps/desktop/src-tauri/src/commands/vcs.rs | replacement_rejects_stale_edits_and_failed_writes |
| BATCH-002 | desktop commands/project.rs and app.rs, bridge/native-content-driver.ts and native-projection-commit.ts, timeline/track-headers/part_02.tsx, verify/bridge-wiring-allowlist.json | tests/projection-base-fence.test.ts, timeline-native-authority-contract.test.ts |
| MEDIA-001 relink | desktop commands/media.rs and app.rs, bridge/native-media-client.ts and media-reconciliation.ts, verify/bridge-wiring-allowlist.json | tests/media-relink-f09.test.ts and relink_row_asset_and_clip_share_one_undo_boundary |
| FRAME-004 | rust/export/crates/decoder/src/gstreamer_provider.rs | late_live_frame_cannot_poison_exact_request_memo |
| FRAME-005 | rust/export/crates/decoder/src/streaming/canonical.rs, types.rs, process.rs, provider.rs, tests.rs | canonical_repeated_and_backward_requests_match_fresh_decode, held_canonical_response_preserves_request_and_accounts_bytes |
| MEDIA-001 follow-up | desktop commands/media.rs, editor bridge/media-reconciliation.ts | tests/media-project-reconciliation.test.ts, relink_row_asset_and_clip_share_one_undo_boundary |
| TIME-003 | rust/engine/crates/octavius-core/src/reducer/{clips,keyframes}.rs, apps/editor-ui/src/features/editor/engine/engine-core/{reducer,split-keyframes}.ts | reducer/tests/edit_ops_tests.rs, timeline_ops_tests.rs, tests/split-fade-ownership.test.ts |
| AUDIO-002 | Same split reducer and UI files | split_preserves_outer_fades_and_refuses_cuts_inside_envelopes, split-fade-ownership.test.ts |

## Overwrite boundary follow-up

- Overwrite animation and fades — rust/engine/crates/octavius-core/src/timeline_ops.rs and timeline_ops_tests.rs, apps/editor-ui/src/features/editor/timeline/timeline-overwrite.ts and tests/timeline-overwrite.test.ts, shared split-keyframes.ts.

## Qualification follow-up

- Agent task ownership gate — apps/editor-ui/src/features/editor/ai/runtime/agent-tasks.ts and tests/agent-task-ownership-gate.test.ts.

## Export promotion follow-up

- EXPORT-004 — rust/export/crates/runtime/src/validate.rs, promotion_preserves_unrelated_backup_and_failed_destination.

## Source format and alpha follow-up

- FORMAT-001 — octavius-media/src/media_probe.rs, octavius-app/src/media_ops.rs, verify-source-stream-metadata.py. ALPHA-001 — ner-decoder/src/image_provider.rs, png8_preserves_straight_alpha_in_working_frame.

## PNG alpha output qualification

- ALPHA-001 output qualification uses verify-png-alpha-remediation.py and the existing verify-alpha-export.rs probe.

## Video alpha qualification

- ALPHA-001 video — rust/export/crates/decoder/src/{ffmpeg,frame,types,video_provider,gstreamer_provider}.rs and streaming/{types,provider,tests}.rs. Tests cover source-layout selection and header parsing.

## RENDER-001

- Evaluation and graph — rust/export/crates/evaluation/src/transition_eval.rs and render-graph/src/builder.rs.
- CPU — renderer/src/transitions.rs, timeline/core.rs, timeline/composite/transition.rs and types.rs. Tests — renderer/src/tests/{transitions_tests,transition_gate_tests,temporal_live_tests}.rs.
- GPU — gpu/src/shaders/{dissolve,fp16}.rs.
- Integration — rust/engine/crates/octavius-playback/tests/transition_composition.rs and verify-dissolve-remediation.py.

## FORMAT-002

- rust/export/crates/color/src/source.rs — identity conversion record.
- rust/export/crates/decoder/src/{ffmpeg,frame,video_provider}.rs — layout-aware qualification, validation and tests.
- verify-dissolve-remediation.py --rgb8 / --rgb16 — GPU and decoded export checks, with canonical 16-bit sample assertions.

## AUDIO-004

- rust/export/crates/audio/src/lib.rs — shared track enablement in the three mix entry points.
- rust/engine/crates/octavius-playback/src/audio_session.rs — disabled-track session test.
- verify-track-audio-remediation.py — independently decoded export comparison.

## AUDIO-005 and EFFECT-001

- rust/export/crates/decoder/src/audio_provider.rs and rust/export/crates/audio/src/lib.rs — AAC stream selection and sample-origin alignment.
- rust/export/crates/audio/src/analysis/mod.rs — test references the current analysis version.
- verify-aac-origin.py and verify-aac-origin.rs — independent sample comparisons.
- apps/editor-ui/src/features/editor/engine/engine-core/reducer.ts — supported video alias lookup.
- apps/editor-ui/tests/audio-effect-chain-guard.test.ts — hydration and insertion regression.

## MASK-001/002 and TIME-005

- apps/desktop/src-tauri/src/commands/mask_intel.rs — source mapping, decode validation, ownership fence and staging failure handling.
- rust/export/crates/mask-intel/src/{inference,error}.rs — accurate backend capability and unsupported temporal tracking.
- rust/export/crates/mask-intel/tests/prompt_track.rs — backend and propagation checks.
- apps/editor-ui/src/features/editor/player/object-selection-overlay.tsx and control-item/common/mask-intelligent-controls.tsx — invalidate stale inference and reject failed results.
- run-mask-native-remediation.py, verify-mask-remediation.rs and run-mask-remediation.cjs — focused IPC and mounted overlay probes.
- apps/editor-ui/src/features/editor/engine/clip-speed-edit.ts and panels/effect-controls/sections/time-opacity-section.tsx — one clip update for speed and duration.
- apps/editor-ui/tests/clip-speed-edit.test.ts — atomic update and local history checks.

## MASK-003

- apps/desktop/src-tauri/src/commands/mask_intel.rs — shared source mapping, failed/stale publication guards and unique set identity.
- apps/editor-ui/src/features/editor/control-item/common/{mask-tracking-run.ts,mask-track-controls.tsx} — reject unsupported directions and stale results.
- apps/editor-ui/src/features/editor/bridge/native-mask-tracking-client.ts — document scalar hints as legacy.
- verify-mask-remediation.rs and run-mask-native-remediation.py — registered IPC and reverse-speed mapping checks.
