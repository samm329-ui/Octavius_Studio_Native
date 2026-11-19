# Tauri / Next.js Production Packaging — Scoped Investigation

**Status:** investigation complete; **decision required before any build or architecture change.**
**Scope:** steps 1–4 only (inspect integration, determine intended architecture, identify `frontendDist`
incompatibility, present viable approaches). No preview/rendering/decoder/GPU/transport/export code was
changed. No distributable build was produced (gated on approval).

## 1. Findings (read-only, verified this session)

### F1 — `frontendDist` is NOT actually broken; the report's blocker #1 is stale

`apps/desktop/src-tauri/tauri.conf.json`:
- `frontendDist: ../../editor-ui/out`
- `beforeBuildCommand: pnpm --dir ../editor-ui build:tauri`

`apps/editor-ui/scripts/build-tauri.mjs` is a purpose-built generator that:
1. runs `pnpm build` (`tsc -p ../../connector/tsconfig.json && next build`);
2. copies `.next/static` → `out/_next/static`;
3. copies the prerendered `.next/server/app/index.html` → `out/index.html`;
4. copies `.next/server/app/edit.html` → `out/edit/index.html` (when present);
5. copies `public/` → `out/`.

`apps/editor-ui/out/` **exists** (regenerated 2026-11-17) with `index.html`, `edit/`, `_next/static/`,
`fonts/`, `ffmpeg/`, and image assets. `docs/bench/BENCHMARK_NOTES.md` (2026-11-13) predates this script
and its claim that no `out/` exists is no longer true. **No architecture change is needed to make
`frontendDist` resolvable.**

### F2 — the CLI `cargo metadata` failure is a PATH issue, not an architecture issue

`pnpm --dir apps/desktop tauri` → `tauri build` (CLI `@tauri-apps/cli` 2.11.4).

- `tauri info` from `apps/desktop` **without** modification reports `✘ Cargo: not installed!`.
- With `C:\Users\jishu\.cargo\bin` prepended to `PATH`, the same command reports
  `✔ cargo 1.97.1`, `✔ rustup 1.29.0`, `✔ stable-x86_64-pc-windows-msvc` and resolves
  `frontendDist`/`build-type` correctly.

Rust itself works throughout this session; only the pnpm→Node→Tauri subprocess chain loses the Rust
bin directory. This is an **environment/launch configuration** fix (pass the environment explicitly
or launch the CLI from a shell where the Rust bin is on PATH), not a reason to change the app.

### F3 — API routes are optional features, not core preview dependencies

There are 15 `route.ts` files (`/api/pexels*`, `/api/transcribe*`, `/api/caption-backend`,
`/api/media-search*`, `/api/render*`, `/api/uploads/*`, `/api/voices`, `/api/research/download`).
48 `/api/` references live in feature modules: Pexels media search, auto-caption, voice-over,
transcription, upload presign, research browser, SFX — none in the import/preview/playback/Timeline
core. Core operations go through typed Tauri IPC (`octavius_*` commands, ORPV v2 frame stream).

Consequence: a static artifact can plausibly support the acceptance matrix (import → timeline → play →
pause → seek → scrub → still → historical). **This is an inference, not a runtime fact** — no packaged
app has been launched. Cloud/AI features will be unavailable in a packaged build; that is acceptable
for the acceptance matrix only if you confirm those features are out of scope for it.

### F4 — bundle resources are present and gated

`build.rs` verifies `browser-runtime/` (manifest with required files) and the ffmpeg payload on every
build (debug and release). `tauri.conf.json` maps source `browser-runtime` → bundle target `browser/`
and ships `ffmpeg-9.0.2-essentials_build/bin/{ffmpeg,ffprobe}.exe` (present, ~100 MB each). No missing
bundle input was found.

## 2. What remains genuinely blocked

1. **4K source absent** — the 3840×2160@25 fps media from the plan is not on this machine; only
   720×1280 and 1920×1080 files exist. Requires you to obtain the specified file.
2. **GUI acceptance** — automation is prohibited, but a packaged app can be launched and the scenarios
   executed **manually by you or an authorised tester** (your clarification). No GUI run has occurred.
3. **Runtime verification of the static artifact** — whether the prerendered HTML + static chunks
   hydrate correctly without a Next server is unverified. Must be confirmed by launching a built app.

## 3. Viable packaging approaches and architectural consequences

| Approach | What it is | Consequences | Fit for acceptance matrix |
|---|---|---|---|
| **A — Use the existing static artifact** (RECOMMENDED) | Keep `build-tauri.mjs` + `frontendDist: out`; fix the PATH propagation so `tauri build` sees cargo; launch and manually test. No source change. | No architecture change. Cloud/AI `/api/*` features unavailable in the bundle. `out/` is regenerated on every build, so no stale-artifact risk. | **Best.** Directly produces the binary needed for manual acceptance. |
| **B — Next `output: 'export'`** | True static export mode. | Would break or constrain all 15 API routes; requires porting/removing them. This is a real architecture change — explicitly warned against. | Poor — high risk, unrelated to the performance questions. |
| **C — Local Next production server** | Shell spawns/embeds a Node production server; `frontendDist` unused. | Requires Node on the end user's machine; new process lifecycle, update and crash-recovery surface. | Viable long-term but heavy for an acceptance run. |
| **D — Defer / dev-shell only** | Keep status quo (Next dev + `tauri dev`). | No distributable binary; GUI acceptance cannot happen. | Not acceptable if the matrix must run. |

## 4. Recommendation and requested decision

**Recommend Approach A** for the acceptance environment: it uses the already-working static-artifact
pipeline, changes no application architecture, and fixes the only build-tool issue (PATH) at the launch
level. Approach B should not be taken merely to satisfy packaging.

**Approval needed before I proceed** (per the task scope): confirm Approach A, and confirm that the
cloud/AI `/api/*` features being absent from the packaged build is acceptable for the acceptance matrix.

Once approved, the remaining work is:
1. Produce a distributable release build with the Rust bin on PATH (`pnpm --dir apps/desktop tauri build`).
2. You obtain the specified 4K source.
3. You / an authorised tester launch the packaged app and execute the 10 scenarios cold/warm, ≥5 runs,
   ≥200 frames, sampling on/off — manually (no automation).
4. Export the unified `PerfReport` (already carries `import_samples`, `decode_samples`, ORPV byte
   counters) plus the frontend presentation trace, then re-run the decision table from real GUI evidence.

## 5. Preserved / not touched

No code was modified this session. No performance optimisation, preview rewrite, decoder scheduling,
compositor, raster policy, invalidation or export change was made. The seven prior commits and all four
instrumentation stages remain intact.
