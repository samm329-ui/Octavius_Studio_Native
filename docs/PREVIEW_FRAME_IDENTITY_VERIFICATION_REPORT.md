# ORPV v2 Frame Identity & Presentation Fencing — Verification Report

Change: `preview-and-performance` step 2 (frame identity before VCS Preview).
Branch: `fix/preview-and-performance-issues`. Base: `7bab81124`.
Status: Implemented · Unit-tested · Contract-tested · Independently audited · Remediated. Not E2E-tested in the packaged app.

## 1. What changed

- Added ORPV v2: 72-byte header carrying `context_kind`, `context_id`, `generation`, `revision`, monotonic `sequence`, `timestamp_us`, opaque `frame_index` (`src/preview_identity.rs`).
- `FrameStream` assigns a monotonic publication sequence per attachment (across generation changes), stamps every message, holds the channel lock across `send` (removing the take/send/reinsert reattachment race), and allocates a fresh `context_id` per attach.
- `octavius_preview_attach_stream` now returns a `PreviewStreamBinding` — the only active-context authority, including the immutable timebase. The stale `octavius://preview-frame` event is not used.
- All three active producers migrated: live delivery (`Live`), paused/cached stills (`PausedStill`), and the identity struct. No raw v1 emitter remains.
- Frontend gate (`preview-context.ts`): rejects unknown versions/kinds, cross-context frames, older generation, older revision, duplicate/older sequences; v1 is diagnostic-only and never painted. Generation/revision are compared only inside the active context; sequence is monotonic across generations.
- Liveness (`webgpu-preview-state.ts`, `native-preview.ts`): `"live"` only after a successful canvas upload and only while fresh; no `latest !== null` / `framesPresented > 0` false-green.

## 2. Why

The canvas previously painted every arriving ORPV message with no identity, so several producers could present a stale frame. Context identity is a prerequisite for the fourth producer (historical VCS preview).

## 3. Files

Rust: `preview_identity.rs` (new), `frame_stream.rs`, `lib.rs`, `commands/preview_stream.rs`, `preview_loop/delivery.rs`, `state/render.rs`.
TypeScript: `preview-context.ts` (new), `webgpu-preview-canvas.tsx`, `webgpu-preview-state.ts`, `native-preview.ts`.
Tests: `apps/desktop/src-tauri/src/preview_identity.rs` (inline), `frame_stream.rs` (inline), `apps/editor-ui/tests/preview-frame-identity.test.ts` (new).

## 4. Architecture rules affected

§4 typed models, §5 fail-closed, §6 deterministic identity, §8 temporal rules (no float math in presentation path), §12 bounded allocation, §14 UI↔native separation (preview never authors state). No compositor/effect/mask/transition/export/FPS file was changed.

## 5. Tests executed

- `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml -p octavius-tauri-shell --lib preview_identity` → 2 passed.
- `cargo test ... --lib frame_stream` → 5 passed.
- `cargo test ... -p octavius-tauri-shell --lib` → 1072 passed, 0 failed, 1 ignored.
- `node --import tsx --test tests/preview-frame-identity.test.ts` → 11 passed, 0 failed.
- `npm run typecheck` → clean.
- `npm test` (editor-ui) → 3579 passed, 0 failed.
- Baseline engine suite (unchanged by this commit): `cargo test --manifest-path rust/engine/Cargo.toml -p octavius-vcs -p octavius-core -p octavius-format` → 824 passed, 0 failed.

## 6. Exact results

Baseline before change: shell lib 1069 passed / 1 ignored; editor-ui 3577 tests. After change: shell lib 1072 passed / 1 ignored (+3 new Rust tests); editor-ui 3579 (+11 new TS tests, 9 of which are in the new file; 2 net from other files). All new tests pass; no pre-existing test reddened.

## 7. Known limitations

- `HistoricalVcs` and `CachedPreview` are represented in the wire/gate but have no native producer yet — the historical producer is the next change. `setHistoricalPreviewContext` / `exitHistoricalPreviewContext` are currently exercised by regression tests only.
- Detach does not invalidate frontend authority; queued frames from a detached stream could still pass the gate. Detach is not used by the canvas today; this belongs to the stream-attachment-lifecycle change (step 6).
- The liveness timer is module-global and is not cleared on canvas unmount (harmless).
- Full `cargo test --workspace` still fails to compile for pre-existing `octavius-tauri-shell` example/rlib reasons; the narrow `--lib` command is the reliable baseline. Not fixed here.
- No packaged-app / GUI E2E run: WebView2 paint and visual parity are unverified.

## 8. Remaining work

1. VCS Preview containment + isolated historical renderer (step 3) — including `HistoricalVcs` producer wiring and a visible read-only banner with Exit Preview.
2. Generation/cancellation ownership (step 4), rational frame-time consistency (step 5), stream attachment lifecycle incl. detach invalidation (step 6), decoder config + measurement (step 7), performance (step 8).

## Independent audit remediation

An independent source audit found a blocker (D1): stills stamped `PausedStill` were rejected because the canvas admitted only `Live`, freezing paused preview on the last live frame. Fixed by scoping admission to the attachment's `context_id` with an allowed producer-role set (`Live`/`PausedStill`/`CachedPreview` for a live attachment; `HistoricalVcs` only for a historical session), with a regression test. Also fixed D3 (exit restored sequence 0, admitting queued pre-history frames) by preserving the last admitted live observation across the historical session, with a regression test. D4 (stale init response) fixed with an epoch check. D5/D7 remain as noted in §7.
