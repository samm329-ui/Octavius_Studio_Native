# Phase 0 — Release Baseline and System Resource Telemetry

**Status:** IN PROGRESS — telemetry implemented and verified; packaged GUI matrix **BLOCKED** awaiting permitted manual execution.
**Specification:** `docs/PREVIEW_REPAIR_IMPLEMENTATION_PLAN.md` v13, Phase 0.
**Baseline HEAD before implementation:** `f2ad82252672dddb592867194a57064d213466f5`.

## 1. Verified environment

| Item | Value |
|---|---|
| Branch | `fix/preview-and-performance-issues` |
| HEAD (pre-implementation) | `f2ad82252672dddb592867194a57064d213466f5`, clean tree |
| Shell | Tauri v2, WebView2 157.0.4341.60 |
| GPU adapter | NVIDIA GeForce GTX 1650, driver 610.91, 4096 MiB (Intel UHD secondary) |
| Monitor | 1536×864 |
| Rust | cargo/rustc 1.97.1 |
| Node/pnpm | v24.12.0 / 10.30.2 |
| Release shell | `D:\octavius-tauri-target\release\octavius-tauri-shell.exe` (rebuilt 2026-11-19) |
| Bundles | MSI + NSIS under `D:\octavius-tauri-target\release\bundle\` |
| 4K source | `...\project-3aa464adfcda479c8b899\assets\d8f05b2076e5b29c.mp4` — 3840×2160, 25/1 fps, 43.8 s, 214.4 MB |
| 720p source | `...\project-3aa464adfcda479c8b899\assets\5c61224f6bbf4e83.mp4` — 720×1280, 30/1 fps, 30.5 s, 5.3 MB |
| Second 720p | `b98578cf3f00a2b2.mp4` — 720×1280, 30000/1001 fps, 9.1 s |
| Dev/HMR state | No dev Tauri shell; one orphan node process (PID 27752) not used for measurements |

## 2. Telemetry implementation (instrumentation-only)

Added `resource_telemetry` (facade) plus `resource_telemetry_platform` and `resource_telemetry_pdh`, replacing a single over-limit file. No new crate dependency: PDH is called through a minimal `extern "system"` FFI to `pdh.dll`; existing `windows` 0.61.3 features cover `GetSystemTimes`, `GetProcessTimes`, `GetProcessMemoryInfo`, Toolhelp and DXGI.

| Requirement | Implementation |
|---|---|
| CPU system/process/per-core % | `GetSystemTimes` (busy = kernel − idle + user) and `GetProcessTimes`; per-core from PDH `\Processor(*)\% Processor Time`; both conventions exposed (`per_core`, `normalized`) with logical processor count, raw deltas and sample window |
| GPU engines | PDH `\GPU Engine(*)\Utilization Percentage`; **individual instances preserved**, grouped by engine class and PID parsed from the instance name; no summed adapter figure; adapter identity from existing DXGI `GpuUsage` |
| RAM | `GlobalMemoryStatusEx` (system), `GetProcessMemoryInfo`/`PROCESS_MEMORY_COUNTERS_EX` for working set, private bytes and **peak** working set |
| FFmpeg children | Toolhelp enumeration of `ffmpeg*` processes; query-only `OpenProcess` handles (no `wait()`), CPU time, working set, peak memory, exit records with final cumulative CPU/peak |
| Cadence/bounds | 500 ms dedicated sampler thread; bounded ring of 2048 samples (~17 min); opt-in via `OCTAVIUS_RESOURCE_TELEMETRY=1`; Tauri commands start/stop/summary/export to `resource-reports/` |
| Unavailable metrics | `Option<f64>` per engine/CPU value, `unavailable_reason` on GPU section; no estimation, no VRAM/GPU-busy substitution |
| Separation | Resource samples exported as a **separate artifact**, correlated with `octavius_preview_perf_export` by monotonic `perf::now_ms()` |

Handle ownership: the decoder keeps sole `wait()`/reaping ownership of its `std::process::Child`; telemetry only opens short-lived `PROCESS_QUERY_LIMITED_INFORMATION` handles and closes them after each sample. No competing reaper.

## 3. Verification executed

| Check | Command | Result |
|---|---|---|
| Targeted telemetry tests | `cargo test --lib --manifest-path apps/desktop/src-tauri/Cargo.toml --no-default-features resource_telemetry` | **6 passed, 0 failed** |
| Live Windows capture | same test, `--nocapture` | `system_per_core≈308–437%`, **451 GPU engine instances**, **9 per-core counters** observed; engine classes 3D, VideoDecode, VideoProcessing, Copy; PIDs parsed correctly |
| Full shell lib suite | `cargo test --lib --manifest-path apps/desktop/src-tauri/Cargo.toml --no-default-features` | **1107 passed, 0 failed, 1 ignored** (baseline was 1101; +6 new) |
| Frontend static artifact | `pnpm --dir apps/editor-ui build:tauri` | exit 0, artifact at `apps/editor-ui/out` |
| Release build | `pnpm --dir apps/desktop tauri build` | exit 0; shell + MSI + NSIS rebuilt |
| Release smoke | launch with `OCTAVIUS_PREVIEW_PERF=1`, `OCTAVIUS_RESOURCE_TELEMETRY=1` | alive after 12 s, `profile=release`, `[TELEMETRY] resource sampler started (500 ms cadence)`, 0 ERROR lines, closed gracefully |

First release build attempt failed in `beforeBuildCommand` (`pnpm build` inside `build-tauri.mjs`); the same command succeeded when run directly and the retry succeeded. Root cause was a transient build-environment failure, not an application defect; no application/build script change was made.

Known limitation: the DXGI VRAM query returned 0 in the unit-test process context; it must be re-checked inside the full release application before treating VRAM numbers as valid. GPU busy percentages are real PDH counter readings.

## 4. Packaged GUI matrix — BLOCKED

The v13 matrix requires manual interaction with the packaged application (import, timeline add, play/pause, five fixed 4K seek positions, ruler scrubbing, panel resize). GUI automation is not authorized (no Playwright, no prohibited GUI automation), and no permitted native-GUI interaction tool is available. Therefore **no GUI operation has been performed and no GUI result is claimed**.

### Exact manual procedure awaiting an authorized tester

1. Launch `D:\octavius-tauri-target\release\octavius-tauri-shell.exe` with `OCTAVIUS_PREVIEW_PERF=1` and `OCTAVIUS_RESOURCE_TELEMETRY=1`.
2. In DevTools console run `localStorage.setItem("octavius.presentationTrace","1")`; use `window.__octaviusPresentationTrace.dump()` after each scenario.
3. For each individual operation below, run it **at least five times**, recording cold and warm results separately and the actual sample count:
   - 720p: play 10 s; pause; resume; repeated play/pause; resize while paused; resize while playing (double-click expand); repeated ruler scrubbing.
   - 4K: import; add to timeline / initial preview; play; pause; seek to 1,000 / 8,000 / 16,000 / 24,000 / 36,000 ms (each position its own count); ruler scrubbing; Program Monitor resize.
4. After each scenario export `octavius_preview_perf_export` and `octavius_resource_telemetry_export`.
5. Note any black screen, stalled frame, or long task with the timestamp and frame identity shown by the trace.

Until these steps are executed by a human, Phase 0 cannot produce release presentation numbers or approved numeric targets, and Phases 1–5 remain gated.

## 5. Bottleneck ranking and targets

No release-profile bottleneck ranking or numeric success target can be asserted from the evidence available here. The existing debug-only findings (1.6–4.2 s still fetch, `held-underrun`, restarts 2→9, 33 MB 4K raster) remain hypotheses to confirm or refute with the release matrix. Targets must be derived from the release measurements, never invented.
