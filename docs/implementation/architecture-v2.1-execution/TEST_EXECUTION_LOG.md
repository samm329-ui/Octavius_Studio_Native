# Test execution log

## Autonomous completion mission

[Mission phase records](MISSION_PHASES.md) link every phase from 26 through 59 to its exact command, working directory, PID, UTC timestamps, exit code, source fingerprints, combined output and sampled process-tree resources. Failed and guarded attempts are retained. The [completion verdict](V21_COMPLETION_VERDICT.md) distinguishes successful fixtures from unverified gates.

The records below include historical and subsequent focused runs. See the closure sections and command metadata for final outcomes, failures and recovery.

- 2026-12-25T22:30:54.840754 — cargo test -p ner-audio --lib channel_waveform (rust/export): exit 0, 27.7s. Log phase1-channel-tests.log.

- 2026-12-25T22:34:49.716851 — cargo check --lib (shell): exit 0, 49.1s. Log phase1-shell-check.log.

- 2026-12-25T22:37:43.850443 — ['cargo', 'test', '-p', 'ner-audio', '--lib', 'channel_waveform'] (rust/export): exit 0, 8.7s. Log phase1-integrated-audio.log.

- 2026-12-25T22:38:27.360907 — ['cargo', 'check', '--lib'] (apps/desktop/src-tauri): exit 0, 43.5s. Log phase1-integrated-shell.log.

- 2026-12-25T22:38:39.745225 — ['pnpm.cmd', 'exec', 'tsc', '--noEmit'] (apps/editor-ui): exit 0, 12.4s. Log phase1-ui-typecheck.log.

- 2026-12-25T22:40:45.295738 START ['cargo', 'test', '-p', 'ner-audio', '--lib', 'decoder_policy_reports_backend_and_preserves_pcm'], cwd D:\Octavius_Studio_Native\rust\export, budget 180s, expected test results, log phase1-decoder-policy.log.
  PID 39584.
  Watchdog 0.0s, PID 39584 alive, log 0 bytes.
  Result exit 101, 20.0s.

- 2026-12-25T22:41:05.327747 START ['cargo', 'test', '-p', 'ner-evaluation', '--lib', 'interval_index::tests'], cwd D:\Octavius_Studio_Native\rust\export, budget 480s, expected test results, log phase4-index-contracts.log.
  PID 21660.
  Watchdog 0.0s, PID 21660 alive, log 0 bytes.
  Watchdog 30.1s, PID 21660 alive, log 148 bytes.
  Watchdog 60.3s, PID 21660 alive, log 148 bytes.
  Watchdog 90.3s, PID 21660 alive, log 148 bytes.
  Watchdog 120.4s, PID 21660 alive, log 175 bytes.
  Watchdog 150.4s, PID 21660 alive, log 676 bytes.
  Watchdog 180.4s, PID 21660 alive, log 676 bytes.
  Watchdog 210.5s, PID 21660 alive, log 704 bytes.
  Watchdog 240.5s, PID 21660 alive, log 704 bytes.
  Watchdog 270.5s, PID 21660 alive, log 728 bytes.
  Watchdog 300.6s, PID 21660 alive, log 793 bytes.
  Watchdog 330.6s, PID 21660 alive, log 1119 bytes.
  Watchdog 360.7s, PID 21660 alive, log 3452 bytes.

- 2026-12-25T22:47:06.971778 START ['node', '--import', 'tsx', '--test', 'tests/timeline-drag-session-contract.test.ts'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase3-drag-contract.log.

- 2026-12-25T22:47:06.976419 PID 23792.

- 2026-12-25T22:47:08.980672 exit 0, 2.0s.

- 2026-12-25T22:47:09.097582 START ['pnpm.cmd', 'exec', 'tsc', '--noEmit'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase9-ui-typecheck.log.

- 2026-12-25T22:47:09.138621 PID 29916.

- 2026-12-25T22:47:25.155677 exit 0, 16.1s.
  Watchdog 390.7s, PID 21660 alive, log 5404 bytes.
  Watchdog 420.8s, PID 21660 alive, log 5611 bytes.
  Watchdog 450.8s, PID 21660 alive, log 6103 bytes.
  Result exit 101, 473.8s.

- 2026-12-25T22:48:59.106684 START ['cargo', 'test', '--lib', 'persisted_chunks_validate_and_recover_corruption'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 720s, expected test results, log phase1-waveform-store.log.
  PID 36568.
  Watchdog 0.0s, PID 36568 alive, log 0 bytes.
  Watchdog 30.0s, PID 36568 alive, log 2551 bytes.
  Watchdog 60.1s, PID 36568 alive, log 2551 bytes.
  Watchdog 90.1s, PID 36568 alive, log 5134 bytes.
  Watchdog 120.1s, PID 36568 alive, log 5134 bytes.
  Watchdog 150.1s, PID 36568 alive, log 6483 bytes.
  Watchdog 180.1s, PID 36568 alive, log 6682 bytes.
  Watchdog 210.1s, PID 36568 alive, log 8046 bytes.
  Watchdog 240.1s, PID 36568 alive, log 9856 bytes.
  Watchdog 270.2s, PID 36568 alive, log 14969 bytes.
  Watchdog 300.2s, PID 36568 alive, log 15634 bytes.
  Watchdog 330.2s, PID 36568 alive, log 41665 bytes.
  Result exit 101, 350.2s.

- 2026-12-25T22:56:04.841482 START ['cargo', 'test', '-p', 'ner-audio', '--lib', 'decoder_policy_reports_backend_and_preserves_pcm'], cwd D:\Octavius_Studio_Native\rust\export, budget 180.0s, expected test output, log phase1-decoder-policy-recheck.log.

- 2026-12-25T22:56:04.844441 PID 6472.

- 2026-12-25T22:56:28.865269 exit 0, 24.0s.

- 2026-12-25T22:56:28.965441 START ['cargo', 'test', '-p', 'ner-evaluation', '--lib', 'interval_index::tests'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test output, log phase4-index-recheck.log.

- 2026-12-25T22:56:28.970305 PID 3588.

- 2026-12-25T22:57:32.023945 exit 0, 63.0s.

- 2026-12-25T22:57:32.450068 START ['cargo', 'test', '-p', 'octavius-playback', '--lib', 'clock_observation_resets_output_count_on_seek'], cwd D:\Octavius_Studio_Native\rust\engine, budget 480.0s, expected test output, log phase2-clock-contract.log.

- 2026-12-25T22:57:32.472025 PID 2580.

- 2026-12-25T22:58:28.070161 START ['pnpm.cmd', 'exec', 'tsc', '--noEmit'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase3-text-typecheck.log.

- 2026-12-25T22:58:28.085028 PID 23124.

- 2026-12-25T22:58:50.106298 exit 0, 22.0s.

- 2026-12-25T22:58:50.350169 START ['node', '--import', 'tsx', '--test', 'tests/timeline-drag-session-contract.test.ts'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase3-drag-final.log.

- 2026-12-25T22:58:50.369947 PID 38320.

- 2026-12-25T22:58:52.371955 exit 0, 2.0s.

- 2026-12-25T23:04:11.328557 START ['node', '--import', 'tsx', '--test', 'tests/effect-param-coalescer.test.ts'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase3-effect-gesture.log.

- 2026-12-25T23:04:11.339415 PID 33708.

- 2026-12-25T23:04:13.341631 exit 0, 2.0s.

- 2026-12-25T23:04:13.913252 START ['pnpm.cmd', 'exec', 'tsc', '--noEmit'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase9-selector-typecheck.log.

- 2026-12-25T23:04:13.941513 PID 32864.

- 2026-12-25T23:04:56.009328 exit 0, 42.1s.

- 2026-12-25T23:05:32.955273 TIMEOUT PID 2580, log 10339 bytes. Terminating process tree.

- 2026-12-25T23:05:33.190709 TIMED OUT, 480.7s.

- 2026-12-25T23:05:33.364205 START ['cargo', 'check', '--lib'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 360.0s, expected test output, log phase1-shell-recheck.log.

- 2026-12-25T23:05:33.372278 PID 33720.

- 2026-12-25T23:06:48.610275 START ['rustfmt', '--edition', '2021', 'rust/engine/crates/octavius-playback/src/device_clock.rs'], cwd D:\Octavius_Studio_Native, budget 120.0s, expected test output, log phase2-clock-format.log.

- 2026-12-25T23:06:48.618313 PID 37452.

- 2026-12-25T23:06:49.619937 exit 0, 1.0s.

- 2026-12-25T23:07:13.424843 exit 0, 100.1s.

- 2026-12-25T23:07:13.555119 START ['cargo', 'test', '--lib', 'persisted_chunks_validate_and_recover_corruption'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 720.0s, expected test output, log phase1-store-recheck.log.

- 2026-12-25T23:07:13.563668 PID 21920.

- 2026-12-25T23:12:39.896200 exit 101, 326.3s.

- 2026-12-25T23:14:23.024949 START ['cargo', 'check', '--lib'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 480.0s, expected test output, log phase9-shell-final.log.

- 2026-12-25T23:14:23.032999 PID 17376.

- 2026-12-25T23:14:51.572014 START ['pnpm.cmd', 'exec', 'tsc', '--noEmit'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase3-trim-typecheck.log.

- 2026-12-25T23:14:51.604714 PID 25916.

- 2026-12-25T23:15:10.613259 exit 0, 19.0s.

- 2026-12-25T23:16:26.105498 exit 0, 123.1s.

- 2026-12-25T23:16:26.217251 START ['cargo', 'build', '--bin', 'octavius-tauri-shell'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 1200.0s, expected test output, log phase9-app-build.log.

- 2026-12-25T23:16:26.225760 PID 30008.

- 2026-12-25T23:21:43.511468 START ['node', '--import', 'tsx', '--test', 'tests/timeline-trim-lifecycle.test.ts'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase3-trim-lifecycle.log.

- 2026-12-25T23:21:43.519009 PID 39376.

- 2026-12-25T23:21:45.520395 exit 0, 2.0s.

- 2026-12-25T23:24:08.610381 exit 0, 462.4s.

- 2026-12-25T23:24:08.760653 START ['cargo', 'test', '-p', 'ner-evaluation', '--lib', 'interval_index::tests'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test output, log phase4-transition-recheck.log.

- 2026-12-25T23:24:08.769207 PID 21116.

- 2026-12-25T23:25:01.792570 exit 0, 53.0s.

- 2026-12-25T23:25:01.883305 START ['cargo', 'test', '-p', 'octavius-playback', '--lib', 'clock_observation_resets_output_count_on_seek'], cwd D:\Octavius_Studio_Native\rust\engine, budget 720.0s, expected test output, log phase2-clock-recheck.log.

- 2026-12-25T23:25:01.890321 PID 26668.

- 2026-12-25T23:28:28.891423 START ['node', '--import', 'tsx', '--test', 'tests/native-gesture-batch.test.ts', 'tests/native-gesture-batch-contract.test.ts'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase3-keyframe-cancel.log.

- 2026-12-25T23:28:28.899750 PID 17436.

- 2026-12-25T23:28:30.901258 exit 0, 2.0s.

- 2026-12-25T23:31:17.175801 exit 0, 375.3s.

- 2026-12-25T23:31:17.291678 START ['cargo', 'test', '--lib', 'persisted_chunks_validate_and_recover_corruption'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 720.0s, expected test output, log phase1-store-final.log.

- 2026-12-25T23:31:17.296558 PID 32944.

- 2026-12-25T23:31:39.426408 START ['pnpm', 'exec', 'tsc', '--noEmit'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase9-final-typecheck.log.

- 2026-12-25T23:31:48.348549 START ['pnpm.cmd', 'exec', 'tsc', '--noEmit'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase9-final-typecheck-retry.log.

- 2026-12-25T23:31:48.367869 PID 24928.

- 2026-12-25T23:32:15.384872 exit 0, 27.0s.

- The preceding `pnpm` launch failed before starting a process because Windows exposes the PowerShell shim. Retried with `pnpm.cmd`, which passed. No typecheck ran in the failed launch.

- 2026-12-25T23:37:06.074562 START ['cargo', 'test', '-p', 'ner-evaluation', '--lib', 'interval_index::tests'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test output, log phase5-dependency-cache.log.

- 2026-12-25T23:37:06.085408 PID 27616.

- 2026-12-25T23:37:06.543712 exit 0, 349.2s.

- 2026-12-25T23:37:41.098552 exit 0, 35.0s.

- 2026-12-25T23:37:41.220895 START ['cargo', 'test', '-p', 'ner-audio', '--lib', 'selected_audio_stream_matches_across_decoders'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test output, log phase1-stream-selection.log.

- 2026-12-25T23:37:41.225052 PID 31588.

- 2026-12-25T23:38:04.255434 exit 101, 23.0s.

- 2026-12-25T23:38:04.333143 START ['cargo', 'test', '-p', 'octavius-playback', '--lib', 'device_clock::tests'], cwd D:\Octavius_Studio_Native\rust\engine, budget 480.0s, expected test output, log phase2-device-clock.log.

- 2026-12-25T23:38:04.347050 PID 21768.

- 2026-12-25T23:39:51.416950 START ['rustfmt', '--edition', '2021', 'rust/export/crates/evaluation/src/dependency_view.rs', 'rust/export/crates/evaluation/src/clip_cache.rs'], cwd D:\Octavius_Studio_Native, budget 120.0s, expected test output, log phase5-new-files-format.log.

- 2026-12-25T23:39:51.430693 PID 37500.

- 2026-12-25T23:39:52.432006 exit 0, 1.0s.

- 2026-12-25T23:40:53.413797 exit 0, 169.1s.

- 2026-12-25T23:40:53.506274 START ['cargo', 'test', '-p', 'octavius-playback', '--lib', 'pcm_ring::tests'], cwd D:\Octavius_Studio_Native\rust\engine, budget 480.0s, expected test output, log phase2-ring-rates.log.

- 2026-12-25T23:40:53.506274 PID 23744.

- 2026-12-25T23:43:58.710490 START ['cargo', 'test', '-p', 'ner-audio', '--lib', 'selected_audio_stream_matches_across_decoders'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test output, log phase1-stream-diagnose.log.

- 2026-12-25T23:43:58.719209 PID 27844.

- 2026-12-25T23:43:59.578882 exit 0, 186.1s.

- 2026-12-25T23:44:07.722426 exit 101, 9.0s.

- 2026-12-25T23:44:07.800599 START ['cargo', 'test', '-p', 'ner-evaluation', '--lib', 'interval_index::tests'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test output, log phase5-cache-final.log.

- 2026-12-25T23:44:07.806565 PID 26556.

- 2026-12-25T23:44:39.818711 exit 0, 32.0s.

- 2026-12-25T23:47:34.562028 START ['cargo', 'test', '-p', 'ner-audio', '--lib', 'selected_audio_stream_matches_across_decoders'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test output, log phase1-stream-geometry-final.log.

- 2026-12-25T23:47:34.567913 PID 32028.

- 2026-12-25T23:47:52.576783 exit 101, 18.0s.

- 2026-12-25T23:48:50.862239 START ['cargo', 'test', '-p', 'ner-audio', '--lib', 'selected_audio_stream_matches_across_decoders'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test output, log phase1-stream-sample-trim.log.

- 2026-12-25T23:48:50.867805 PID 13072.

- 2026-12-25T23:49:06.897804 exit 0, 16.0s.

- 2026-12-25T23:52:54.015952 START ['cargo', 'test', '-p', 'octavius-playback', '--lib', '--features', 'audio-device', 'device_resampler'], cwd D:\Octavius_Studio_Native\rust\engine, budget 480.0s, expected test output, log phase2-device-resampler.log.

- 2026-12-25T23:52:54.023547 PID 13216.

- 2026-12-25T23:56:12.138003 exit 101, 198.1s.

- 2026-12-25T23:56:22.492637 START ['cargo', 'test', '-p', 'octavius-playback', '--lib', '--features', 'audio-device', 'device_resampler'], cwd D:\Octavius_Studio_Native\rust\engine, budget 480.0s, expected test output, log phase2-device-resampler-recheck.log.

- 2026-12-25T23:56:22.499828 PID 37060.

- 2026-12-25T23:57:33.532077 exit 0, 71.0s.

- 2026-12-25T23:58:59.582395 START ['cargo', 'test', '-p', 'octavius-playback', '--lib', '--features', 'audio-device', 'device_resampler'], cwd D:\Octavius_Studio_Native\rust\engine, budget 480.0s, expected test/build output and process CPU activity, log phase2-device-filter.log, watchdog phase2-device-filter.resources.jsonl.

- 2026-12-25T23:58:59.593342 PID 39688.

- 2026-12-26T00:00:19.855120 exit 0, 80.3s.

- 2026-12-26T00:01:17.467234 START ['cargo', 'test', '-p', 'octavius-playback', '--lib', '--features', 'audio-device', 'device_rate_conversion_uses_device_clock'], cwd D:\Octavius_Studio_Native\rust\engine, budget 480.0s, expected test/build output and process CPU activity, log phase2-device-clock-integration.log, watchdog phase2-device-clock-integration.resources.jsonl.

- 2026-12-26T00:01:17.473230 PID 36956.

- 2026-12-26 phase2-device-clock-integration was interrupted during compilation by an accidental console interrupt. Last watchdog sample at 20.1s showed rustc CPU advancing. No test result was produced. The recorded process tree has exited. Re-run after the integration changes.

- 2026-12-26T00:02:23.525688 START ['cargo', 'test', '-p', 'octavius-playback', '--lib', '--features', 'audio-device', 'device_rate_conversion_uses_device_clock'], cwd D:\Octavius_Studio_Native\rust\engine, budget 480.0s, expected test/build output and process CPU activity, log phase2-device-clock-final.log, watchdog phase2-device-clock-final.resources.jsonl.

- 2026-12-26T00:02:23.538227 PID 11844.

- 2026-12-26T00:05:34.127245 exit 0, 190.6s.

- 2026-12-26T00:07:04.738855 START ['cargo', 'test', '-p', 'ner-evaluation', '--lib', 'interval_index::tests'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test/build output and process CPU activity, log phase5-expanded-dependencies.log, watchdog phase5-expanded-dependencies.resources.jsonl.

- 2026-12-26T00:07:04.746780 PID 28524.

- 2026-12-26T00:07:54.891119 exit 0, 50.2s.

- 2026-12-26T00:08:11.718315 START ['node', '--import', 'tsx', '--test', 'tests/native-gesture-batch.test.ts', 'tests/native-gesture-batch-contract.test.ts'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test/build output and process CPU activity, log phase3-gesture-reconciliation.log, watchdog phase3-gesture-reconciliation.resources.jsonl.

- 2026-12-26T00:08:11.729068 PID 33760.

- 2026-12-26T00:08:21.746501 exit 0, 10.0s.

- 2026-12-26T00:08:30.018622 START ['pnpm.cmd', 'exec', 'tsc', '--noEmit'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test/build output and process CPU activity, log phase9-types-final.log, watchdog phase9-types-final.resources.jsonl.

- 2026-12-26T00:08:30.058398 PID 22096.

- 2026-12-26T00:08:50.115149 exit 0, 20.1s.

- 2026-12-26T00:08:58.893349 START ['cargo', 'test', '-p', 'ner-audio', '--lib', 'selected_audio_stream_matches_across_decoders', '--', '--nocapture'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test/build output and process CPU activity, log phase1-stream-metrics.log, watchdog phase1-stream-metrics.resources.jsonl.

- 2026-12-26T00:08:58.899697 PID 34156.

- 2026-12-26T00:09:18.948517 exit 0, 20.1s.

- 2026-12-26T00:10:00.603359 START ['pnpm.cmd', 'exec', 'tsc', '--noEmit'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test/build output and process CPU activity, log phase9-panel-types.log, watchdog phase9-panel-types.resources.jsonl.

- 2026-12-26T00:10:00.615233 PID 18792.

- 2026-12-26T00:10:10.632459 exit 0, 10.0s.

- 2026-12-26T00:10:20.783341 START ['cargo', 'test', '-p', 'ner-runtime', '--lib', 'cancelled_matte_export_leaves_no_partial_output', '--', '--nocapture'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test/build output and process CPU activity, log phase8-export-cancel.log, watchdog phase8-export-cancel.resources.jsonl.

- 2026-12-26T00:10:20.795285 PID 24840.

- 2026-12-26T00:11:31.025617 exit 0, 70.2s.

- 2026-12-26T00:11:46.654104 START ['cargo', 'build', '--bin', 'octavius-tauri-shell'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 1200.0s, expected test/build output and process CPU activity, log phase9-app-final.log, watchdog phase9-app-final.resources.jsonl.

- 2026-12-26T00:11:46.659303 PID 25112.

- 2026-12-26T00:17:07.745551 exit 0, 321.1s.

- 2026-12-26T00:19:35.996792 START ['cargo', 'build', '--bin', 'octavius-tauri-shell'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 1200.0s, expected test/build output and process CPU activity, log phase7-warm-build.log, watchdog phase7-warm-build.resources.jsonl.

- 2026-12-26T00:19:36.003589 PID 31376.

- 2026-12-26T00:21:16.369178 exit 0, 100.4s.

- 2026-12-26T00:21:20.892104 START ['cargo', 'test', '--lib', 'only_optional_render_ahead_uses_background_reservations'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 720.0s, expected test/build output and process CPU activity, log phase7-warm-test.log, watchdog phase7-warm-test.resources.jsonl.

- 2026-12-26T00:21:20.898337 PID 24308.

- 2026-12-26T00:22:51.150050 exit 0, 90.3s.

- 2026-12-26T00:23:03.755597 START ['cargo', 'test', '--lib', 'audio_waveform_tests'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 480.0s, expected test/build output and process CPU activity, log phase1-waveform-integration-final.log, watchdog phase1-waveform-integration-final.resources.jsonl.

- 2026-12-26T00:23:03.755597 PID 21704.

- 2026-12-26T00:24:34.043504 exit 0, 90.3s.

- 2026-12-26T00:26:20.037845 START ['cargo', 'test', '-p', 'ner-evaluation', '--lib', 'interval_index::tests'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test/build output and process CPU activity, log phase4-membership-final.log, watchdog phase4-membership-final.resources.jsonl.

- 2026-12-26T00:26:20.053713 PID 9508.

- 2026-12-26T00:27:00.163238 exit 101, 40.1s.

- 2026-12-26T00:27:19.061594 START ['cargo', 'test', '-p', 'ner-evaluation', '--lib', 'interval_index::tests'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test/build output and process CPU activity, log phase4-membership-recheck.log, watchdog phase4-membership-recheck.resources.jsonl.

- 2026-12-26T00:27:19.067980 PID 29868.

- 2026-12-26T00:27:49.141199 exit 0, 30.1s.

- 2026-12-26T00:28:11.899640 START ['cargo', 'test', '-p', 'ner-evaluation', '--lib', 'interval_index::tests'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test/build output and process CPU activity, log phase4-membership-random.log, watchdog phase4-membership-random.resources.jsonl.

- 2026-12-26T00:28:11.902677 PID 34292.

- 2026-12-26T00:28:41.974335 exit 0, 30.1s.

- 2026-12-26T00:29:08.378682 START ['cargo', 'build', '--bin', 'octavius-tauri-shell'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 1200.0s, expected test/build output and process CPU activity, log phase9-app-membership-final.log, watchdog phase9-app-membership-final.resources.jsonl.

- 2026-12-26T00:29:08.383609 PID 19060.

- 2026-12-26T00:32:48.987896 exit 0, 220.6s.


## Correctness and resource ownership closure

Command metadata below is recorded by the bounded evidence runner. Host timestamps include their original +05:30 offset. Each JSON file preserves the exact argument array, working directory, budget, PID, times, exit code and classification. Logs preserve compiler warnings and failures. A PID identifies the launched process; a full process tree was not sampled. Rust counts are passed, failed, ignored, measured, filtered. Node counts are read from the log footer.

| Record | Outcome | Tests | Duration (s) |
|---|---|---|---|
| [phase10-background-admission](phase10-background-admission.json) · [log](phase10-background-admission.log) | PASS (0) | [[1, 0, 0, 0, 68]] | 10.344 |
| [phase10-evaluation-oracle](phase10-evaluation-oracle.json) · [log](phase10-evaluation-oracle.log) | PASS (0) | [[36, 0, 0, 0, 439]] | 36.406 |
| [phase10-existing-ui](phase10-existing-ui.json) · [log](phase10-existing-ui.log) | PASS (0) | tests=81, pass=81, fail=0, cancelled=0, skipped=0, todo=0 | 2.172 |
| [phase10-playback-structural](phase10-playback-structural.json) · [log](phase10-playback-structural.log) | PASS (0) | [[5, 0, 0, 0, 0]] | 166.172 |
| [phase10-ui-typecheck-initial](phase10-ui-typecheck-initial.json) · [log](phase10-ui-typecheck-initial.log) | PASS (0) | — | 21.516 |
| [phase11-desktop-debug](phase11-desktop-debug.json) · [log](phase11-desktop-debug.log) | PASS (0) | — | 186.797 |
| [phase11-ui-transaction](phase11-ui-transaction.json) · [log](phase11-ui-transaction.log) | FAIL (1) | tests=63, pass=62, fail=1, cancelled=0, skipped=0, todo=0 | 3.407 |
| [phase12-desktop-batch](phase12-desktop-batch.json) · [log](phase12-desktop-batch.log) | PASS (0) | — | 73.922 |
| [phase12-native-batch](phase12-native-batch.json) · [log](phase12-native-batch.log) | PASS (0) | [[2, 0, 0, 0, 315]] | 39.0 |
| [phase13-lab-budget](phase13-lab-budget.json) · [log](phase13-lab-budget.log) | PASS (0) | [[1, 0, 0, 0, 15]] | 42.469 |
| [phase13-ui-typecheck](phase13-ui-typecheck.json) · [log](phase13-ui-typecheck.log) | PASS (0) | — | 21.593 |
| [phase14-desktop-final](phase14-desktop-final.json) · [log](phase14-desktop-final.log) | FAIL (101) | — | 60.156 |
| [phase14-device-resampler](phase14-device-resampler.json) · [log](phase14-device-resampler.log) | FAIL (101) | — | 105.484 |
| [phase15-desktop-retry](phase15-desktop-retry.json) · [log](phase15-desktop-retry.log) | FAIL (101) | — | 77.219 |
| [phase15-ui-transaction](phase15-ui-transaction.json) · [log](phase15-ui-transaction.log) | FAIL (1) | tests=64, pass=62, fail=2, cancelled=0, skipped=0, todo=0 | 3.281 |
| [phase16-desktop-recovery](phase16-desktop-recovery.json) · [log](phase16-desktop-recovery.log) | PASS (0) | — | 93.344 |
| [phase16-ui-recovery](phase16-ui-recovery.json) · [log](phase16-ui-recovery.log) | PASS (0) | tests=65, pass=65, fail=0, cancelled=0, skipped=0, todo=0 | 2.515 |
| [phase16-ui-typecheck](phase16-ui-typecheck.json) · [log](phase16-ui-typecheck.log) | PASS (0) | — | 22.844 |
| [phase17-callback-safety](phase17-callback-safety.json) · [log](phase17-callback-safety.log) | PASS (0) | [[1, 0, 0, 0, 310]] | 28.422 |
| [phase17-device-resampler](phase17-device-resampler.json) · [log](phase17-device-resampler.log) | PASS (0) | [[1, 0, 0, 0, 311]] | 89.735 |
| [phase17-evaluation](phase17-evaluation.json) · [log](phase17-evaluation.log) | PASS (0) | [[37, 0, 0, 0, 439]] | 42.14 |
| [phase17-protocol](phase17-protocol.json) · [log](phase17-protocol.log) | PASS (0) | [[11, 0, 0, 0, 59]] | 8.359 |
| [phase18-desktop-final](phase18-desktop-final.json) · [log](phase18-desktop-final.log) | PASS (0) | — | 134.344 |
| [phase18-diff-check](phase18-diff-check.json) · [log](phase18-diff-check.log) | PASS (0) | — | 0.25 |
| [phase18-evaluation](phase18-evaluation.json) · [log](phase18-evaluation.log) | PASS (0) | [[37, 0, 0, 0, 439]] | 137.125 |
| [phase18-format-check](phase18-format-check.json) · [log](phase18-format-check.log) | PASS (0) | — | 0.078 |
| [phase19-ui-contracts](phase19-ui-contracts.json) · [log](phase19-ui-contracts.log) | PASS (0) | tests=65, pass=65, fail=0, cancelled=0, skipped=0, todo=0 | 3.766 |
| [phase19-ui-types](phase19-ui-types.json) · [log](phase19-ui-types.log) | PASS (0) | — | 9.609 |
| [phase20-ime](phase20-ime.json) · [log](phase20-ime.log) | PASS (0) | tests=8, pass=8, fail=0, cancelled=0, skipped=0, todo=0 | 0.532 |
| [phase20-ui-types](phase20-ui-types.json) · [log](phase20-ui-types.log) | PASS (0) | — | 13.437 |
| [phase21-callback-safety](phase21-callback-safety.json) · [log](phase21-callback-safety.log) | PASS (0) | [[1, 0, 0, 0, 311]] | 1.359 |
| [phase21-export-cancel](phase21-export-cancel.json) · [log](phase21-export-cancel.log) | PASS (0) | [[1, 0, 0, 0, 74]] | 51.11 |

The earlier standalone phase17 callback log is retained if present. The later runner record supplies the complete command metadata. Historical evidence above remains unchanged.

| Record | Outcome | Tests | Duration (s) |
|---|---|---|---|
| [phase22-preservation](phase22-preservation.json) · [log](phase22-preservation.log) | PASS (0) | Preservation hashes and status | 5.750 |
| [phase22-final-diff-check](phase22-final-diff-check.json) · [log](phase22-final-diff-check.log) | PASS (0) | Whitespace check | 0.593 |

## Integrated correctness follow-up

The following commands used `CARGO_TARGET_DIR=D:\\octavius-integration-target-d0f65a9a` and four Cargo jobs. The desktop build also set `TAURI_CONFIG` to `{"identifier":"studio.octavius.integrationd0f65a9a"}`. Its identity differs from the preserved candidate.

| Record | Command and result |
|---|---|
| [Desktop build](phase23-isolated-desktop-build.log) | `cargo build --bin octavius-tauri-shell` from `apps/desktop/src-tauri` passed. |
| [Store fixture build](phase23-store-probe-build.log) | `cargo build -p octavius-app --example editor_bridge_probe` from `rust/engine` passed. |
| [Initial Store integration](phase23-store-integration-initial.log) | `pnpm exec tsx --test tests/native-store-integration.test.ts` passed before the legacy cancellation characterization was added. |
| [Store recheck](phase23-store-integration-recheck.log) | Same command failed because the test retained the old router fence after direct undo/redo. The fixture now resets the router as native hydration does. |
| [Store integration](phase23-store-integration-final.log) | Same command passed with the legacy cancellation characterization. |
| [UI type check](phase23-ui-typecheck.log) | `pnpm exec tsc --noEmit --incremental false` passed. |
| [Initial route](phase23-route-initial.log) | Isolated Next route returned HTTP 500 due to Next resolving across drive roots. |
| [Route recovery](phase23-route-retry.log) | The isolated route returned HTTP 200 after copying Next into the temporary UI. This establishes route compilation only. |
| [Initial export lifecycle](phase24-export-reservation-initial.log) | `cargo test -p ner-runtime --lib export_lifecycle_tests::export_reservation_survives_render_and_releases_on_cancel_and_failure -- --exact --test-threads=1` failed with zero-width fixture settings. |
| [Export lifecycle recheck](phase24-export-reservation-recheck.log) | Same command passed, with 75 tests filtered, from `rust/export`. The fixture wraps the real export pipeline in a background reservation and cancels during rendering, then exercises a missing-source failure. |

The Store integration uses `OCTAVIUS_STORE_PROBE` pointing at the built example. The fixture substitutes JSON lines for Tauri IPC. The attempted isolated desktop launch was rejected by the tool with “blocked by policy”; no more specific reason was supplied. The desktop probe was not run.

The [epoch recheck](phase23-store-integration-epoch.log) passed after adding stale-fence rejection following project replacement. The [final type check](phase23-ui-typecheck-final.log) passed. The [final export test](phase24-export-reservation-final.log) passed after formatting the test. The [preservation comparison](phase25-preservation.log) found nine additional caption-style changes since the follow-up snapshot and the intended export test change. The staged patch hash and HEAD matched the snapshot.

The [candidate and snapshot hashes](phase25-candidate-and-snapshot.log) matched all recorded values. The first isolated route retry also failed to resolve a copied Next dependency. Its [error](phase23-route-retry-initial-error.log) and the [successful retry warnings](phase23-route-retry-warnings.log) are retained.

To reproduce the Store fixture, build `editor_bridge_probe` with Cargo, set `OCTAVIUS_STORE_PROBE` to that example executable, then run the TypeScript test from `apps/editor-ui`. The desktop probe must be mounted only in a disposable profile at `/integration-proof?disposable=1`. It was compiled by TypeScript but has not been run in a desktop webview.
