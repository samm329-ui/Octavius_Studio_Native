# OAMR Phase 0 — Closure & MatteCache Correctness Gate Report

**Date:** 2026-12-24
**Repository:** `D:\Octavius_Studio_Native`
**Branch:** `production-readiness`
**HEAD:** `580b2983ce29e351c98b5b8d2c14832e40af645a`
**Staged changes:** None (`git diff --cached --stat` empty)
**Diff check:** `git diff --check` exited `0` (clean)
**Free RAM at close:** `1.73 GiB / 7.84 GiB` (below `3.0 GiB` release-build threshold)

---

## 1. Final Gate Status

| Gate | Status | Notes |
|---|---|---|
| Phase 0 correctness & resource safety | **COMPLETE (`TEST-CONFIRMED`)** | All 4 Phase 0 items + Step 3 audio test isolation implemented and verified. |
| MatteCache single-cache consolidation | **COMPLETE (`TEST-CONFIRMED`)** | Private FIFO `provider_dir::FrameCache` deleted; `DirectoryMatteProvider` shares `AppState.matte_cache`. |
| MatteCache coherency (range invalidation + forced sync) | **COMPLETE (`TEST-CONFIRMED`)** | `invalidate_mask_range_inner` invalidates render caches when `removed > 0`; `sync_preview_matte(force = true)` invalidates project-referenced sets only, replaces provider unconditionally, and invalidates render caches. |
| Arc-aware eviction & accounting contract | **COMPLETE (`SOURCE-CONFIRMED` / `TEST-CONFIRMED`)** | Eviction/invalidation removes stale lookup entries even when external `Arc`s exist; external `Arc` stays memory-safe; cache accounts cache-owned entries only (documented `drop_ref` contract). |
| Release benchmark baseline & HEAD provenance | **BLOCKED** | Free RAM remained `0.85–1.77 GiB` (`< 3.0 GiB` safety threshold). |
| Phase 1 execution | **NOT STARTED** | Awaiting sufficient RAM (`>= 3.0 GiB`), baseline capture, and explicit approval. |

---

## 2. Targeted Invalidation Correction (`commands/mattes.rs`)

- **Before:** `sync_preview_matte(state, force = true)` called global `state.matte_cache.evict_lru_to(0)`, flushing unrelated cached matte sets and relying on `while self.retained_bytes > 0` (which would skip zero-capacity entries).
- **After:** Calls `collect_matte_versions(&project)?` and runs `cache.invalidate_mask(set_id)` for each referenced `set_id` only:
  - Preserves unrelated cached matte sets.
  - Unconditionally removes project-referenced entries even if externally held via `Arc<MatteFrame>` or zero-capacity.
  - Calls `state.replace_preview_matte(signature, provider)` (refreshing `SetLayout`) and `state.invalidate_render_caches()` (clearing stale `frame_cache` & bumping revision/generation).
  - Preserves the same-signature no-op optimization when `force = false`.
- **Source-level review note:** `provider_for_project` public signature is preserved; `provider_for_project_with_cache` adds optional shared cache attachment; lock order drops `store`/`assets_base` before provider construction and drops `matte_cache` before `preview_matte` / `publish_gate` / `frame_cache`.

---

## 3. Focused Regression Tests (29/29 MatteCache & Desktop Matte Tests Passed)

| Suite / Command | Result | Tag |
|---|---|---|
| `cargo test --manifest-path rust/export/Cargo.toml -p ner-mask-intel --lib cache` | **16 passed, 0 failed, 0 ignored** (0.04s) | `TEST-CONFIRMED` |
| `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib "matte"` | **13 passed, 0 failed, 0 ignored** (0.22s) | `TEST-CONFIRMED` |
| **Combined focused MatteCache + desktop matte total** | **29 passed, 0 failed, 0 ignored** | `TEST-CONFIRMED` |

Key verified regression tests:
- `tests::preview_matte_tests::forced_sync_evicts_externally_held_arc_targets_set_only_and_reconciles_accounting` (7-step check: external `Arc` stays safe with original bytes, `"unrelated-set"` stays cached, stale `cache.get` returns `None`, new provider returns updated bytes with `!Arc::ptr_eq`, accounting matches cache-owned bytes before and after dropping `old_arc`).
- `tests::preview_matte_tests::forced_sync_replaces_provider_and_refreshes_same_signature_contents_and_layout` (`force = false` no-op preserves provider `Arc` & `frame_cache`; `force = true` replaces provider, clears `frame_cache`, bumps revision, resolves newly widened `33333.matte`, renders flipped pixels).
- `commands::mask_intel::tests::invalidate_mask_range_invalidates_frame_cache_only_when_entries_removed` (`1 passed, 0 failed` in prior turn: `removed == 0` preserves `frame_cache`; `removed == 1` bumps revision & evicts stale frame).

Additional Phase 0 suites verified prior to this final two-file diff (unchanged files):
- `ner-gpu --lib`: **49 passed, 0 failed, 0 ignored** (GTX 1650).
- `ner-mask-intel --lib`: **51 passed, 0 failed**; `--test foundation`: **16 passed, 0 failed**; `--test editor_workflow_acceptance`: **1 passed, 0 failed**.
- `ner-runtime --lib validate`: **12 passed, 0 failed** (real 2560×1440 & 3840×2160 H.264 MP4s).
- `octavius-core --lib timeline_ops`: **22 passed, 0 failed**.
- `ner-audio --lib` (default parallel, 4 runs): **144 passed, 0 failed** × 4.

---

## 4. Working-Tree Reconciliation (`17 files changed, +1586 / -139`)

All 17 modified tracked files are strictly scoped to Phase 0, Step 3 (`ner-audio` test isolation), and MatteCache closure/coherency/eviction:
- `apps/desktop/src-tauri/src/commands/mask_intel.rs`
- `apps/desktop/src-tauri/src/commands/mattes.rs`
- `apps/desktop/src-tauri/src/state/core.rs`
- `apps/desktop/src-tauri/src/state/preview_matte.rs`
- `apps/desktop/src-tauri/src/tests/preview_matte_tests.rs`
- `rust/engine/crates/octavius-core/src/timeline_ops.rs`
- `rust/engine/crates/octavius-core/src/timeline_ops_tests.rs`
- `rust/export/crates/audio/src/lib.rs`
- `rust/export/crates/gpu/src/executor/passes.rs`
- `rust/export/crates/gpu/src/executor/tests.rs`
- `rust/export/crates/gpu/src/lib.rs`
- `rust/export/crates/gpu/src/readback_ring.rs`
- `rust/export/crates/mask-intel/src/cache.rs`
- `rust/export/crates/mask-intel/src/lib.rs`
- `rust/export/crates/mask-intel/src/provider_dir.rs`
- `rust/export/crates/mask-intel/src/provider_dir_tests.rs`
- `rust/export/crates/runtime/src/validate.rs`

All 10 pre-existing committed forensic reports in `docs/oamr-forensics-2026-12-23/` and all pre-existing untracked fixtures/artifacts were preserved untouched.

---

## 5. Exact Phase 1 Entry Blockers & Required Baseline Measurements

### Blockers
1. **Free RAM gate (`BLOCKED`):** Available physical RAM is `1.73 GiB` (must be `>= 3.0 GiB` before running release builds or memory-intensive benchmark sweeps).
2. **Benchmark binary provenance (`BLOCKED`):** Existing pre-built `export_profile.exe`, `project_scale_bench.exe`, `stress_campaign.exe`, and `decode_stress.exe` lack embedded commit provenance and predate commits made on `2026-12-23`.

### Required Baseline Measurements (Once Free RAM >= `3.0 GiB`)
Rebuild from verified current HEAD + working tree and record `HEAD` SHA, dirty-tree status, build flags/profile, build timestamps, and executable SHA-256 hashes for:
1. `rust/export/crates/runtime/examples/export_profile.rs` (both `Rgba8Fast` **and** `Rgba16FloatQuality`; record `pipeline_init` separately from steady-state frame rate across 360p single, 720p single, 720p multilayer, 1440p, and 4K).
2. `rust/engine/crates/octavius-app/examples/project_scale_bench.rs` (`--counts 100,500,1000,2000` and `--mode splitcompare --counts 2000`, plus 4-hour fixture editing profile).
3. `rust/export/crates/decoder/examples/decode_stress.rs` (sweep `streams = 1, 2, 3, 4, 6, 8, 12` × `threads = 1, 2, 4` on 720p30 long-GOP).

### Phase 1 Notes (Do Not Execute Until Approved)
- Keep all Phase 1 work strictly within existing OAMR components (no parallel architecture, no weakened validation, no silent quality downgrade).
- Minor deferred items noted for awareness: stale `ReclaimerPolicy::Exempt` comment in `rust/export/crates/protocol/src/resource_pressure.rs:115-119`, `octavius_mask_invalidate_range` having zero current UI/TS callers (future callers must pass `set_id`), and `MIN_CLIP_MS` vs `sequence_min_clip_ms` policy clarification.
