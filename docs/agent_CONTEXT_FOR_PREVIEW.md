Agent Handoff — Preview Diagnostics Logging
What this was about
The user asked for manual-testing support: detailed, always-visible terminal/devtools logs across the entire paused-preview chain (UI → native dispatch → render → pixel publish), covering sliders, multiple/adopted effects, existing + adopted transitions, playhead position/sync, CPU attribution, time remapping, effect-control-panel adjust options, and clip-vs-preview appearance. The point: every symptom must map to a concrete log sequence so fixes are evidence-driven. No renderer rewrites, no UI redesigns, no behavior changes beyond logging and two small additive fixes (below).
Repo layout (Windows, D:\Octavius_Studio_Native)
- apps/editor-ui/ — React UI. Preview player in src/features/editor/player/, panels in src/features/editor/panels/, dispatch in src/features/editor/bridge/, tests in tests/. Runner: node --import tsx --test <file> from apps/editor-ui. Typecheck: npx tsc --noEmit. Tabs for indentation, file-scoped // @ts-nocheck headers on test files.
- apps/desktop/src-tauri/ — Tauri shell (own workspace, package octavius-tauri-shell). Key file src/lib.rs (~11k lines, pre-existing rustfmt drift everywhere — only keep your own lines fmt-clean). Tests: cargo test --lib <filter> from that dir.
- rust/engine/ — workspace incl. rust/engine/crates/octavius-core (reducer). rust/export/ — workspace incl. evaluation, renderer, preflight, audio, tests.
- Git: working tree has staged baseline work + unstaged logging work; untracked files listed below. Never commit unless asked.
Ground rules learned this session
- Async cancellation here is cooperative polling (cancel flags / gen-rev checks), not real task abort. Never claim real cancellation exists.
- [PV] TS logging must be gated behind isNativeShell() and a mute switch; never console.* unconditionally in hot paths (real user perf). pvError always prints.
- Rust logs use tracing with target: "native_preview" (NOT println!); subscriber is tracing_subscriber::fmt with RUST_LOG fallback info,native_preview=info in lib.rs run(). Debug-level logs are silent by default.
- biome check --write reflows entire files — do not run it on touched files; hand-format to match.
- Wire-shape stability matters: octavius_render_frame's default (no-reqId) command args must stay byte-identical; contract tests pin literals.
- Effect domains live in rust/export/crates/evaluation/src/effect_domain.rs (CPU vs AUDIO). Audio kinds on video clips route to the mixer, never to the pixel path. skip list naming = clips rendered black, not missing from timeline.
Completed work (all verified)
New files:
- apps/editor-ui/src/features/editor/bridge/preview-diag.ts — pvLog/pvWarn/pvError, previewDiagEnabled, setPreviewDiagMuted; mute via globalThis.__OCTAVIUS_NATIVE_DIAG__=false or localStorage["octavius:native-diag"]="0".
- apps/editor-ui/tests/preview-diag-contract.test.ts — 7 tests: real emission capture, gating, reqId/reason threading, wire-shape stability. Passes.
- docs/PREVIEW_DIAGNOSTICS.md — operator manual: enable/mute, exact line catalog, 10-scenario playbook (sliders, multi-fx, both transition panels, audio-on-video, seek sync, time remap, CPU-vs-memory, undo, export), overflow-backtrace procedure, emission-proof section.
- Also from the earlier baseline in this tree (staged, not mine to redo): effect_domain.rs, finite-control extraction, transition visual-target guard + tests.
TS logging ([PV]): native-preview-scrub.ts (reqId counter, reason transport|seek|revision|drag|manual, age/coalesce/supersede/stale/publish heartbeats), native-preview-driver.ts (renderFrame accepts {timeMs,width,height,reqId,reason}; new ipc render_frame + hardCancel legs), native-preview-revision.ts (debounce schedule/reset/fire, drag-throttle summary), dispatch-facade.ts (applied vs DECLINED), effect-controls-panel.tsx (adjust/fx-param/fx-remove), transition-panel.tsx + adopted-transition-panel.tsx (apply with target resolution active-vs-playhead, stored/rejected), native-transport-driver.ts (intents + installed flag), native-preview-always-on.ts, native-preview.ts (publish heartbeat).
Rust logging ([NATIVE-PREVIEW], target native_preview): render_frame_png(time_ms,width,height,req_id,reason) + octavius_render_frame passthrough (sync invoke, backward compatible); per-frame request line, three supersede boundaries (pre/mid/post render), failure lines, done summary with stage timings + raster-vs-out + PNG bytes + named skip list; ReqLog helper (Display: req=<id> reason=<r>); dispatch applied/DECLINED via command_type_name/wire_command_type/log_dispatch_outcome; transport seek requested-vs-landed; PreviewTiming::stage_summary; clip-eval audio-routed-away info (deduped per kind); transition SKIP info; per-kind [FX] timings (debug); audio rack kinds (debug). New test preview_diag_lines_are_emitted_not_dummy asserts real bytes via scoped capture subscriber. Passes.
Contract tests updated for new shapes: driver contract (arg-name set incl. reqId/reason, hardCancel/reason literals), revision contract, native-src-and-executed-pass-parity (pvLog legs).
Verification status (all green at handoff)
- export: 296+80+59+247+24+7+6 pass; engine: 159+214+9+7+1+2 pass; shell: 5 render + 3 diag pass; editor-ui affected: 94+92+51 pass.
- tsc --noEmit: clean on touched files; one pre-existing error in untouched tests/native-preview-contract.test.ts(126,33) (TS2322) — leave it.
- cargo fmt --check: new Rust lines clean; lib.rs has massive pre-existing drift — do not reformat unrelated regions.
Correlation key
req=<n> threads UI→Rust per frame; reason= is one of transport|seek|revision|drag|manual. Largest stage in done total/snap/eval/decode/fx/comp/grade/scale/png = bottleneck. DECLINED (both sides) = UI/Rust divergence. skipped=[names] with no error = false-green black frames.
What's NOT done / next steps
1. No live desktop run, no MP4 inspection, no timing numbers claimed — docs/PREVIEW_DIAGNOSTICS.md §4 is the manual checklist for that.
2. The attempt to multiply with overflow panic is still unidentified; needs a RUST_BACKTRACE=full repro per doc §5. The request line now carries dimension context for it.
3. undo-preserves-brightness-across-mode-switch engine test is ignored (pre-existing); runner summary counts it as passed.
4. PREVIEW_FIX.MD (untracked, caps) is the user's own notes file — read before touching preview behavior.
Useful commands
- node --import tsx --test tests/<name>.test.ts (from apps/editor-ui)
- cargo test --lib <filter> / cargo test -p octavius-tauri-shell --lib preview_diag (from apps/desktop/src-tauri)
- cargo test (from rust/export, rust/engine)
- $env:RUST_LOG="native_preview=debug" for deep Rust logs; RUST_BACKTRACE=full for panics