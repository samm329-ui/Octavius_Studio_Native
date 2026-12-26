# Autonomous mission phase records

Each JSON record contains the exact argument array, working directory, PID, UTC times, exit code, source fingerprints and guard settings. Logs combine stdout and stderr. Resource files contain approximately one-second process-tree samples.

| Phase | Outcome | Exit | Seconds | Evidence |
|---|---|---:|---:|---|
| phase26-nested-ui | fail | 1 | 2.046 | [record](phase26-nested-ui.json) · [log](phase26-nested-ui.log) · [resources](phase26-nested-ui.resources.jsonl) |
| phase26-store-suite | pass | 0 | 29.281 | [record](phase26-store-suite.json) · [log](phase26-store-suite.log) · [resources](phase26-store-suite.resources.jsonl) |
| phase26-ui-types | pass | 0 | 29.313 | [record](phase26-ui-types.json) · [log](phase26-ui-types.log) · [resources](phase26-ui-types.resources.jsonl) |
| phase27-audio | pass | 0 | 31.25 | [record](phase27-audio.json) · [log](phase27-audio.log) · [resources](phase27-audio.resources.jsonl) |
| phase27-evaluation | pass | 0 | 31.313 | [record](phase27-evaluation.json) · [log](phase27-evaluation.log) · [resources](phase27-evaluation.resources.jsonl) |
| phase27-gpu-lifecycle | pass | 0 | 157.469 | [record](phase27-gpu-lifecycle.json) · [log](phase27-gpu-lifecycle.log) · [resources](phase27-gpu-lifecycle.resources.jsonl) |
| phase27-nested-ui | pass | 0 | 2.047 | [record](phase27-nested-ui.json) · [log](phase27-nested-ui.log) · [resources](phase27-nested-ui.resources.jsonl) |
| phase27-playback | fail | 101 | 545.781 | [record](phase27-playback.json) · [log](phase27-playback.log) · [resources](phase27-playback.resources.jsonl) |
| phase28-cache-contract | pass | 0 | 46.407 | [record](phase28-cache-contract.json) · [log](phase28-cache-contract.log) · [resources](phase28-cache-contract.resources.jsonl) |
| phase28-export-lifecycle | pass | 0 | 41.406 | [record](phase28-export-lifecycle.json) · [log](phase28-export-lifecycle.log) · [resources](phase28-export-lifecycle.resources.jsonl) |
| phase28-gpu-adapter | pass | 0 | 5.047 | [record](phase28-gpu-adapter.json) · [log](phase28-gpu-adapter.log) · [resources](phase28-gpu-adapter.resources.jsonl) |
| phase28-nested-ui | pass | 0 | 2.031 | [record](phase28-nested-ui.json) · [log](phase28-nested-ui.log) · [resources](phase28-nested-ui.resources.jsonl) |
| phase28-store-integration | pass | 0 | 2.046 | [record](phase28-store-integration.json) · [log](phase28-store-integration.log) · [resources](phase28-store-integration.resources.jsonl) |
| phase28-store-probe-build | pass | 0 | 9.078 | [record](phase28-store-probe-build.json) · [log](phase28-store-probe-build.log) · [resources](phase28-store-probe-build.resources.jsonl) |
| phase28-timeline-scaling | pass | 0 | 5.062 | [record](phase28-timeline-scaling.json) · [log](phase28-timeline-scaling.log) · [resources](phase28-timeline-scaling.resources.jsonl) |
| phase28-ui-types | pass | 0 | 28.281 | [record](phase28-ui-types.json) · [log](phase28-ui-types.log) · [resources](phase28-ui-types.resources.jsonl) |
| phase29-export-color-parity | pass | 0 | 21.188 | [record](phase29-export-color-parity.json) · [log](phase29-export-color-parity.log) · [resources](phase29-export-color-parity.resources.jsonl) |
| phase29-export-gpu-parity | pass | 0 | 22.188 | [record](phase29-export-gpu-parity.json) · [log](phase29-export-gpu-parity.log) · [resources](phase29-export-gpu-parity.resources.jsonl) |
| phase29-store-integration | pass | 0 | 2.016 | [record](phase29-store-integration.json) · [log](phase29-store-integration.log) · [resources](phase29-store-integration.resources.jsonl) |
| phase29-ui-suite | fail | 1 | 282.235 | [record](phase29-ui-suite.json) · [log](phase29-ui-suite.log) · [resources](phase29-ui-suite.resources.jsonl) |
| phase29-ui-types | resource_guard | 1 | 11.203 | [record](phase29-ui-types.json) · [log](phase29-ui-types.log) · [resources](phase29-ui-types.resources.jsonl) |
| phase30-contract-recheck | fail | 1 | 5.062 | [record](phase30-contract-recheck.json) · [log](phase30-contract-recheck.log) · [resources](phase30-contract-recheck.resources.jsonl) |
| phase30-ui-types | resource_guard | 1 | 7.172 | [record](phase30-ui-types.json) · [log](phase30-ui-types.log) · [resources](phase30-ui-types.resources.jsonl) |
| phase31-ui-suite | pass | 0 | 350.671 | [record](phase31-ui-suite.json) · [log](phase31-ui-suite.log) · [resources](phase31-ui-suite.resources.jsonl) |
| phase31-ui-types | resource_guard | 1 | 18.344 | [record](phase31-ui-types.json) · [log](phase31-ui-types.log) · [resources](phase31-ui-types.resources.jsonl) |
| phase32-playback | resource_guard | 1 | 433.859 | [record](phase32-playback.json) · [log](phase32-playback.log) · [resources](phase32-playback.resources.jsonl) |
| phase32-ui-types-bounded | fail | 134 | 24.297 | [record](phase32-ui-types-bounded.json) · [log](phase32-ui-types-bounded.log) · [resources](phase32-ui-types-bounded.resources.jsonl) |
| phase33-ui-install-offline | fail | 1 | 2.032 | [record](phase33-ui-install-offline.json) · [log](phase33-ui-install-offline.log) · [resources](phase33-ui-install-offline.resources.jsonl) |
| phase34-ui-install | pass | 0 | 51.11 | [record](phase34-ui-install.json) · [log](phase34-ui-install.log) · [resources](phase34-ui-install.resources.jsonl) |
| phase35-ui-release | resource_guard | 1 | 21.375 | [record](phase35-ui-release.json) · [log](phase35-ui-release.log) · [resources](phase35-ui-release.resources.jsonl) |
| phase36-ui-release-retry | fail | 1 | 16.312 | [record](phase36-ui-release-retry.json) · [log](phase36-ui-release-retry.log) · [resources](phase36-ui-release-retry.resources.jsonl) |
| phase37-ui-webpack | pass | 0 | 104.125 | [record](phase37-ui-webpack.json) · [log](phase37-ui-webpack.log) · [resources](phase37-ui-webpack.resources.jsonl) |
| phase38-ui-stage | pass | 0 | 1.016 | [record](phase38-ui-stage.json) · [log](phase38-ui-stage.log) · [resources](phase38-ui-stage.resources.jsonl) |
| phase39-native-release | pass | 0 | 2849.39 | [record](phase39-native-release.json) · [log](phase39-native-release.log) · [resources](phase39-native-release.resources.jsonl) |
| phase40-tauri-bundle-help | pass | 0 | 1.015 | [record](phase40-tauri-bundle-help.json) · [log](phase40-tauri-bundle-help.log) · [resources](phase40-tauri-bundle-help.resources.jsonl) |
| phase41-tauri-bundle | fail | 1 | 1.016 | [record](phase41-tauri-bundle.json) · [log](phase41-tauri-bundle.log) · [resources](phase41-tauri-bundle.resources.jsonl) |
| phase42-tauri-bundle-retry | fail | 1 | 1.031 | [record](phase42-tauri-bundle-retry.json) · [log](phase42-tauri-bundle-retry.log) · [resources](phase42-tauri-bundle-retry.resources.jsonl) |
| phase43-tauri-bundle-default | fail | 1 | 56.531 | [record](phase43-tauri-bundle-default.json) · [log](phase43-tauri-bundle-default.log) · [resources](phase43-tauri-bundle-default.resources.jsonl) |
| phase44-nsis-bundle | fail | 1 | 1.031 | [record](phase44-nsis-bundle.json) · [log](phase44-nsis-bundle.log) · [resources](phase44-nsis-bundle.resources.jsonl) |
| phase45-nsis-bundle-retry | fail | 1 | 3.031 | [record](phase45-nsis-bundle-retry.json) · [log](phase45-nsis-bundle-retry.log) · [resources](phase45-nsis-bundle-retry.resources.jsonl) |
| phase46-release-probe-build | pass | 0 | 607.219 | [record](phase46-release-probe-build.json) · [log](phase46-release-probe-build.log) · [resources](phase46-release-probe-build.resources.jsonl) |
| phase47-nsis-package | fail | 1 | 100.797 | [record](phase47-nsis-package.json) · [log](phase47-nsis-package.log) · [resources](phase47-nsis-package.resources.jsonl) |
| phase48-msi-package | pass | 0 | 406.422 | [record](phase48-msi-package.json) · [log](phase48-msi-package.log) · [resources](phase48-msi-package.resources.jsonl) |
| phase49-nsis-zlib | fail | 1 | 39.313 | [record](phase49-nsis-zlib.json) · [log](phase49-nsis-zlib.log) · [resources](phase49-nsis-zlib.resources.jsonl) |
| phase50-scoped-regression | pass | 0 | 3.031 | [record](phase50-scoped-regression.json) · [log](phase50-scoped-regression.log) · [resources](phase50-scoped-regression.resources.jsonl) |
| phase51-ui-types-final | pass | 0 | 42.469 | [record](phase51-ui-types-final.json) · [log](phase51-ui-types-final.log) · [resources](phase51-ui-types-final.resources.jsonl) |
| phase52-ui-suite-final | pass | 0 | 346.485 | [record](phase52-ui-suite-final.json) · [log](phase52-ui-suite-final.log) · [resources](phase52-ui-suite-final.resources.jsonl) |
| phase53-release-inspection | fail | 1 | 4.047 | [record](phase53-release-inspection.json) · [log](phase53-release-inspection.log) · [resources](phase53-release-inspection.resources.jsonl) |
| phase54-pe-imports | pass | 0 | 1.031 | [record](phase54-pe-imports.json) · [log](phase54-pe-imports.log) · [resources](phase54-pe-imports.resources.jsonl) |
| phase55-release-inspection-retry | pass | 0 | 8.079 | [record](phase55-release-inspection-retry.json) · [log](phase55-release-inspection-retry.log) · [resources](phase55-release-inspection-retry.resources.jsonl) |
| phase56-gpu-counter-test | pass | 0 | 14.14 | [record](phase56-gpu-counter-test.json) · [log](phase56-gpu-counter-test.log) · [resources](phase56-gpu-counter-test.resources.jsonl) |
| phase57-diff-check | pass | 0 | 1.031 | [record](phase57-diff-check.json) · [log](phase57-diff-check.log) · [resources](phase57-diff-check.resources.jsonl) |
| phase58-playback-nonexport | resource_guard | 1 | 421.484 | [record](phase58-playback-nonexport.json) · [log](phase58-playback-nonexport.log) · [resources](phase58-playback-nonexport.resources.jsonl) |
| phase59-playback-render | pass | 0 | 4.047 | [record](phase59-playback-render.json) · [log](phase59-playback-render.log) · [resources](phase59-playback-render.resources.jsonl) |

The phase 32 and 58 playback runs stopped at the memory guard and have no passing result. Phase 56 collected GPU counters without a matching test PID. See the [completion verdict](V21_COMPLETION_VERDICT.md) for interpretation.
