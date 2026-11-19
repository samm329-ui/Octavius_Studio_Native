# GUI 4K A/B — prepared, awaiting active-project switch

Status: **prepared, not executed.** The user controls the active project and
session; this directory does not switch it.

## Three isolated builds (identical capture conditions)

| Binary | Contents | SHA256 (first 16) |
|---|---|---|
| `binaries/head-baseline.exe` | committed HEAD `10eaf8c60` | `616076B8DE6F848D` |
| `binaries/preexisting-only.exe` | HEAD + the pre-existing uncommitted decoder work only (probe cache, decode-edge clamp, HW-accel opt-in, attach-raster/deecode-ceiling hunks) | `CA1F1D5B59D63EBE` |
| `binaries/current-phase1-phase2.exe` | full working tree (pre-existing + Phase 1 + Phase 2) | `52BE12448120DE35` |

This gives the requested separation:
- `head` vs `preexisting-only` → contribution of the earlier decoder work.
- `preexisting-only` vs `current` → contribution of **Phase 1/2 only**.

## Controlled conditions (must be identical for every build)

- Same active 4K project (`project-d90e4ec2b408425281075`, media
  `d8f05b2076e5b29c.mp4`, 3840×2160) — **switched by the user**.
- Same sequence FPS, preview-quality setting, viewport/window size and
  playback interval. The window size comes from `tauri.conf.json` (identical in
  all three builds); the playback interval comes from the built-in
  `OCTAVIUS_PREVIEW_VERIFY=1` driver (ready → 10 s play → seek → 8 s resume),
  so no manual GUI interaction is needed.
- 5 runs per build, p50 and p95 reported.
- Build-only `OCTAVIUS_SKIP_BROWSER_VERIFY=1` was used for all three (the
  preview verify driver does not use the browser runtime).

## Procedure

```powershell
.\capture.ps1 -Binary .\binaries\head-baseline.exe       -Tag head -Runs 5
.\capture.ps1 -Binary .\binaries\preexisting-only.exe    -Tag preexisting -Runs 5
.\capture.ps1 -Binary .\binaries\current-phase1-phase2.exe -Tag current -Runs 5
.\summarize.ps1 -Tags head,preexisting,current
```

Each run writes `runs/<tag>/runNN/{app.out.log,app.err.log,verify.log}`.
The script waits for the verify driver's `RESULT=PASS|FAIL` line before killing
the process (timeout 130 s).

## Metrics captured

- startup probe stages (setup, workers, window, ipc-ready)
- time from BUILD banner to stream attach and to first `[PRESENT]`
- per-frame `raster_us`, `raster_media_us`, `raster_composite_us`
- verify counters: clock ticks, render completed, ring published, delivery
  takes, sink posts, and deliver-rate over the 10 s play window
- PASS/FAIL verdict per run

## Explicitly unmeasured

WebView2 paint, frontend GPU upload, frontend frame latency, CPU/GPU utilisation,
allocation/copy counts, and visual parity of effects/masks/transitions. These
remain open acceptance gates; no estimate is substituted.
