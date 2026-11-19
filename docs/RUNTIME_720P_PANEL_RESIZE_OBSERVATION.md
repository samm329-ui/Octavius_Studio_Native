# Runtime observation — second (720×1280) clip + preview-panel resize (2026-11-18, dev shell)

**Status:** observation verified against the live frontend log; **no conclusion about root cause**, no code change.
Build: dev shell (`profile=debug`), sampling rings NOT enabled. Source: `apps/editor-ui/.next/dev/logs/next-development.log` (session `420d3434`).

## What the user reported
Added a second clip (~720p/1080p, ~30 s). Playback was slightly jittery/laggy. Double-clicked to expand the preview panel, then played/paused repeatedly. Lag increased significantly and then **no preview / no rendering** was observed. Dev server still running.

## Verified evidence (verbatim log fields)

1. **Second clip playback did render** — frames published as `720x1280`:
   - `req=38 reason=transport done age=509ms … 720x1280 skipped=0 PUBLISHED`
   - `req=39 reason=transport done age=996ms … 720x1280 skipped=0 PUBLISHED`
   - `native-preview-delivery {"arrived":20→21,"delivered":20→21,"decoded":0,"decodeErrors":0,"decodeErrors":0,"sharedBridge":false}` — no error path.

2. **Main-thread long tasks escalated during the play/pause sequence** (counts and totals over ~1 s windows):
   - `00:21:28 count=18 totalMs=2916 worstMs=310`
   - `00:21:29 count=9 totalMs=1410 worstMs=530`
   - `00:21:44 count=24 totalMs=4223 worstMs=263`
   - `00:21:46 count=24 totalMs=3322 worstMs=256`
   - `00:21:47 count=25 totalMs=2524 worstMs=157`
   Earlier in the same session (before this clip) long tasks were `count=1, totalMs≈53–99 ms`. This is the "lag increased significantly" the user described — a **frontend main-thread** phenomenon, not decoder or compositor.

3. **Preview-panel resize coincided with the freeze**:
   - `Zoom calculated: 0.28046875 for canvas: 720 x 1280 container: 580 x 359 mode: fit` (×4)
   - `[PV] ipc preview_config enabled=true 252x449`
   - `[PV] ipc preview_config resize 252x449 enabled=true intent=true`
   - Immediately before: `native-preview-stage {"stage":"worker-wait","stageMs":3349}`, `native-preview-perf {"workerState":"waiting","workerMsSinceProgress":5518,"workerLoops":983,"renderRequest":899,"renderCompleted":704,"ringDepth":1,"streamSent":0}`.

4. **Tauri callback warnings** — 21 occurrences of `Couldn't find callback id … (app reloaded while Rust is running an asynchronous operation)`, clustered at `00:21:30` and `00:21:49` (the play/pause and resize moments). In a **dev/HMR** shell this warning frequently accompanies hot reload; it is a **symptom to correlate**, not proof of a frame-delivery defect. No `decodeErrors`/`sharedErrors`/`lastError` were set.

## Correlation (not causation)
- "Slightly jittery/laggy" ↔ main-thread long tasks rising from ~1 to 18–25 per second (2.5–4.2 s of blocked main thread per window).
- "Lag increased after panel resize" ↔ long-task peak (`count=24/25`, `totalMs=4223/3322/2524`) plus `preview_config resize 252x449`.
- "No preview / no rendering" ↔ the last log lines show `workerState=waiting`, `workerMsSinceProgress=5518 ms`, `ringDepth=1`, `streamSent=0`, and logging stops after the resize.

## What is NOT established
- No cause is proven. The long tasks, callback warnings, and worker-wait could be dev/HMR, main-thread saturation from React re-render on resize, a preview re-attach, or a decoder stall — the log cannot separate them.
- Not a release build: none of the §4/§8 release timings or the new Stage A–D rings apply to this run.
- No `canvas_raf_observed_us`, buffer-coverage, or returned-frame dimension samples (rings off).
- The `Couldn't find callback id` warning is not evidence of a broken transport on its own.

## Decision
No optimization authorised. This is added to the consolidated evidence as a **new symptom: frontend main-thread blocking on play/pause + panel resize**. It should be investigated with the release binary and sampling enabled (`OCTAVIUS_PREVIEW_PERF=1`, frontend presentation trace) before any change. No preview, decoder, GPU, transport or export code was modified.
