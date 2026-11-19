# Packaged Release Acceptance Build — Handoff

**Status:** Approach A approved and executed. Acceptance build produced and launched successfully.
**Scope:** acceptance build only — **not** a production-readiness signoff. No Next.js architecture
change, no static-export migration, no local server/Node dependency, and no preview/decoder/GPU/
transport/export pipeline change.

## 1. Exact commands executed

```powershell
# 1. Regenerate the static frontend artifact (purpose-built generator, not a Next architecture change)
pnpm --dir apps/editor-ui build:tauri

# 2. Build the packaged release (PATH fix is the only environment change)
$env:PATH = "C:\Users\jishu\.cargo\bin;" + $env:PATH
pnpm --dir apps/desktop tauri build
```

Both exited **0**. `tauri build` ran `beforeBuildCommand` (`build:tauri`) internally as well, so `out/`
is freshly generated on every build (no stale-artifact risk). The old `out/` was stale (2026-11-17) and
was regenerated (2026-11-18 20:01) so it includes the Stage D instrumentation.

## 2. Artifact paths (exact)

| Artifact | Path | Size |
|---|---|---|
| Frontend artifact | `D:\Octavius_Studio_Native\apps\editor-ui\out` | index.html + edit/ + _next/static + public |
| Release binary | `D:\octavius-tauri-target\release\octavius-tauri-shell.exe` | 95,193,088 bytes |
| MSI installer | `D:\octavius-tauri-target\release\bundle\msi\Octavius Studio_0.1.0_x64_en-US.msi` | 548,831,512 bytes |
| NSIS installer | `D:\octavius-tauri-target\release\bundle\nsis\Octavius Studio_0.1.0_x64-setup.exe` | 464,532,331 bytes |

Bundled resources verified next to the binary: `browser/` (Chromium runtime) and
`ffmpeg-9.0.2-essentials_build/bin/{ffmpeg,ffprobe}.exe`.

## 3. Binary launch result (smoke test)

- Launched from `D:\octavius-tauri-target\release` with stdout/stderr redirected.
- **Stayed alive** after 12–15 s (PID 9324 on the final build); closed gracefully afterwards, 0 leftover processes.
- Log banner: `[NATIVE-PREVIEW][BUILD] shell v0.1.0 profile=release`.
- **0 ERROR lines.** Observed WARNs are transient startup/decoder-readiness notices
  (`video.stream-stall-no-arrival`, `gpu.media-not-ready`) and a driver warning
  (`wgpu_hal::vulkan::adapter: IntegratedGpu Intel Driver is outdated`) — none fatal.
- GPU pipeline, native frame stream, VCS engine and WebView2 asset scope all initialised.
- Logs: `C:\Users\jishu\AppData\Local\Temp\oct_app_final.log` (stdout), `..._final_err.log` (stderr).

## 4. Verified: core scenarios do not depend on excluded API routes

- 15 `/api/*` routes are cloud/AI features (Pexels, transcription, captions, voices, uploads,
  research). They are **not removed or disabled** — they are simply absent from the static artifact.
- Only 4 built chunks contain `/api/` references, and **none are entry points** (not referenced by
  `index.html`). Core startup and the acceptance scenarios use Tauri IPC (`octavius_*`, ORPV v2).
- Cloud/AI features are a documented packaging limitation of this build, not a regression.

## 5. Diagnostics enable/export in the acceptance build

A diagnostics-only, opt-in hook was added (`presentation-trace.ts`, no pipeline behavior change) so
Stage D runtime traces can actually be collected in the packaged app. In WebView2 DevTools console:

```js
localStorage.setItem("octavius.presentationTrace", "1"); location.reload();
// after running scenarios:
JSON.stringify(window.__octaviusPresentationTrace.dump());
```

`dump()` returns `{ enabled, retained, count, dropped }` with the ORPV-correlated
`canvas_raf_observed_us`, parse/pad, enqueue and payload-byte fields. Native Stage A/C samples and ORPV
bytes are exported through the existing `octavius_preview_perf_export` command; launch with
`OCTAVIUS_PREVIEW_PERF=1` in the environment to enable the sampling ring before starting the app.

## 6. Manual acceptance matrix (requires you / an authorised tester — no automation)

Scenarios 1–10 from the plan, cold and warm, ≥5 runs and ≥200 sampled frames per playback scenario:

1. Import a 4K source (3840×2160 @25 fps, 43.8 s) — **source still missing; must be obtained**.
2. Import while another media job is active.
3. Drop the source onto the timeline.
4. Play. 5. Pause/resume. 6. Seek. 7. Scrub. 8. Inspect a paused frame. 9. Historical preview.
10. Repeat 1–9 with 720×1280 @29.97 fps, 9.1 s (a 720×1280 @24 fps file is available locally).

Record failures with logs and reproducible steps. After the runs, export the unified `PerfReport`
(native `import_samples` + `decode_samples` + ORPV bytes) and the frontend presentation trace, then
re-run the six-candidate decision table from the real GUI evidence. No optimisation is authorised
until that evidence exists.

## 7. Remaining acceptance blockers

1. **4K media source** — not present on this machine; only 720×1280 and 1920×1080 files found.
2. **Manual execution** — GUI automation is prohibited; scenarios need a human tester.
3. **Full cloud-feature acceptance** — out of scope for this build (documented limitation).

## 8. Code touched in this task (diagnostics-only, no pipeline change)

- `apps/editor-ui/src/features/editor/player/presentation-trace.ts` — localStorage opt-in flag and
  DevTools dump handle. Verified: `npm run typecheck` clean; presentation-trace 5/5 tests green;
  rebuilt and re-launched successfully.
- `docs/PACKAGING_DELIVERY_INVESTIGATION.md`, `docs/PACKAGING_BUILD_HANDOFF.md`.
