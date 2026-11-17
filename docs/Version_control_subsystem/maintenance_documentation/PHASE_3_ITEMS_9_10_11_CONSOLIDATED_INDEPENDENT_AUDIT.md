# Phase 3 — Items 9 (Captions), 10 (Text), 11 (Color Grading) — Consolidated Independent Audit

**Date:** 2026-11-09 · **Auditor:** independent (did not implement Items 9/10/11) · **Scope:** Items 9, 10, 11 only (Items 6/7/8 accepted earlier; Items 12–16 out of scope). **Role of this document:** surface findings; it does **not** declare Items 9/10/11 accepted — acceptance remains the user's call.
**Git state at audit:** HEAD `189f806e` (`feat(editor): mount Audio tab in the right sidebar`), nothing staged, nothing committed, nothing pushed. Working tree carries the entire uncommitted Phase 3 tree.
**Method:** read-only inspection + measured runs (`cargo test`, `check_line_limits.py`). No edits under `rust/`; no files created other than this document; no git mutations.

---

## 1. Verdicts

| Area | Verdict |
|---|---|
| Ownership / registry / single-ownership | **PASS** |
| Merge behavior (presence matrix; wrappers; contract-only adapter merges; opaque_fail_closed semantics) | **PASS WITH ADVISORIES** (F-2, F-3) |
| Validation / publication gate (representative rules; Error blocks; Warning advisory; NOT_FINITE arm) | **PASS WITH ADVISORIES** (F-5, F-8) |
| Deletion / bindings / restore (plan_restore contract-only; before=Null leak; no cascade missing for grading) | **PASS WITH ADVISORIES** (F-4) |
| Fresh-process & lifecycle durability (real subprocess respawn; byte-identity; lifecycle merges; rejected candidates) | **PASS** |
| Suite & line limits (measured fresh) | **PASS** (one compiler warning; F-6) |
| Legacy & regressions (keyframes/recordly/applied_effects/fonts untouched; F-12/F-13 preserved) | **PASS** (F-1, F-7) |
| Bundled-font mirror (`BUNDLED_FAMILIES` vs `data/fonts/bundled.ts` vs native renderer) | **PASS** (zero drift, verified set-equality) |
| **Overall** | **PASS WITH ADVISORIES** — no CRITICAL/HIGH defect found; global fail-closed discipline holds. **No acceptance sign-off is declared.** |

---

## 2. Measured runs (this audit; not taken from implementing reports)

### 2.1 Test suite — `cargo test --manifest-path rust/engine/Cargo.toml -p octavius-vcs -p octavius-core -p octavius-format`

Measured 2026-11-09; **569 passed / 0 failed** across 50 `test result:` lines.

| Package | Measured | Item 10 report | Item 11 report |
|---|---|---|---|
| octavius-core (lib) | **219 passed** | 219 | 219 |
| octavius-format (lib) | **12 passed** | 12 | 12 |
| octavius-vcs | **338 passed** (14 lib unittests + **324** across 43 integration binaries) | 324 (point-in-time: 555 total) | **338** (569 total) |
| Doc-tests | 0 / 0 / 0 | — | 0 |
| **Total** | **569 passed / 0 failed** | 555 (pre-Item-11) | **569** |

Direct delta check: Item 9 report froze vcs at 312; Items 10+11 added 8+4+10+4 = **26** tests; 312+26 = **338** ✓. Lossless arithmetic across the three checkpoints; no test disappeared. Item 11 report's "569 / 338 / 219 / 12" matches measurement **exactly**. (One anomaly in the audit directive text itself: "416 vcs-agnostic core 219; format 12" — no 416 figure exists anywhere in the measured output; 569 = 338 + 219 + 12. Treated as a stale/typo'd directive figure, not an implementation defect.)

Notable passing harnesses observed in the log: `opaque_fail_closed` (3 tests present, all ok, run 3 time), `durability_item9_test` 4/4, `durability_item10_test` 4/4, `durability_item11_test` 4/4, `caption_adapter_test` 13/13, `text_adapter_test` 8/8, `color_grading_adapter_test` 10/10, `merge_publication_validation_test` ok, `merge/resolution.rs`, `presence_matrix.rs` ok.

### 2.2 Line limits — `python rust/engine/crates/octavius-vcs/scripts/check_line_limits.py rust/engine/crates/octavius-vcs`

**Total scanned: 164 · Compliant: 157 · Warnings: 7 · Violating (>400): 0.**

Exact compliant/warned set measured; warnings are precisely the grandfathered 7:

```
WARN src/adapter/clip_transform.rs 325 · src/adapter/effect.rs 344 · src/adapter/mask.rs 323
WARN src/adapter/registry.rs 340 · src/adapter/track.rs 323 · src/dag.rs 382 · src/merge/mod.rs 325
```

Pinned files for this consolidation (measured, not from reports):

| File | Lines | Report claim | Match |
|---|---|---|---|
| `src/adapter/caption.rs` | **248** | ≤ 250 / "248" | ✓ |
| `src/adapter/text.rs` | **240** | "240" | ✓ |
| `src/adapter/color_grading.rs` | **186** | "~186" | ✓ |
| `src/merge/grading.rs` | **38** | "~38" | ✓ |
| `src/merge/captions.rs` | **21** | "~25" | ✓ (under) |
| `src/merge/json_object.rs` | **215** | — | — |
| `src/schema/caption_schema.rs` / `text_schema.rs` / `color_grading_schema.rs` | 37 / 58 / 54 | ~40/~45/~42 | ✓ (all under) |
| `tests/caption_adapter_test.rs` | 259 | "~200" | over but fine |
| `tests/text_adapter_test.rs` | 187 | "~180" | ✓ |
| `tests/color_grading_adapter_test.rs` | 182 | "~140" | over but fine |
| `tests/durability_item9/10/11_test.rs` | 196 / 160 / 161 | "~160/~150/~160" | ✓ |
| `tests/merge/opaque_fail_closed.rs` | 131 | — | — |

Item 11 report's "164 scanned; 157 compliant; 7 warnings; 0 violations" matches measurement **exactly**. Item 11's "44+ binaries" is imprecise: measured 47 "Running" lines (3 lib unittest binaries + `vcs_cli` + 43 integration binaries); the direction of the error is favorable (more binaries, more coverage), noted only for the record.

### 2.3 Registry-count assertions

Nine test files assert `reg.adapters().len() == 13` with the identical 13-name message: `caption`, `audio`, `clip_transform`, `color_grading`, `effect`, `keyframe`, `mask`, `text`, `transition` adapter tests. **No stale 10/11/12 assertion exists anywhere** (grep over `tests/` for `adapters().len()` / `.len(), 1[123]`). Directive expected "6–8 files"; measured **9**. The canonical factory itself hard-panics on duplicate ids/paths (`expect`), and `SubsystemRegistry::register` pre-validates all paths atomically before committing any (`adapter/registry.rs:93-135`) — duplicate registration is unreachable in production. **No production registration site other than `create_core_subsystem_registry()` exists** (grep for `SubsystemRegistry::new()` and `.register(` across the workspace: only tests and the factory).

---

## 3. Verification matrix (requirement → directive → code path → evidence → measured)

### 3.1 Registry & ownership

| Requirement | Code path | Evidence | Measured |
|---|---|---|---|
| 13 adapters in canonical factory | `adapter/mod.rs:63-92` (`Project, Sequence, Track, Clip, ClipTransform, Effect, Keyframe, Mask, Transition, Audio, Caption, Text, ColorGrading`) | `adapter/mod.rs` read; factory panic-on-duplicate | Factory called in every test; no failure |
| `project.captions` owned only by CaptionAdapter | `CAPTION_SCHEMA` (caption_schema.rs:24); nothing else registers the path | Scan of all adapter-registered schema constants; `manifest`-lite duplicate noted separately (F-9) | No duplicate owner |
| `clip.details.text/fontFamily/fontUrl` owned only by TextAdapter | `TEXT_SCHEMA` (text_schema.rs:19-55) | Scan | No duplicate owner |
| `project.global_grading.enabled/params` only by ColorGradingAdapter | `COLOR_GRADING_SCHEMA` (color_grading_schema.rs:27-54) | Scan | No duplicate owner |
| `clip.applied_effects`/`clip.effect_ids` only EffectAdapter; `clip.keyframe_ids`/`project.keyframes_by_clip`/`project.keyframes` only KeyframeAdapter; `clip.details.transition` only TransitionAdapter; `clip.details.fadeInMs/fadeOutMs` only AudioAdapter; `clip.details.masks.masks`/`maskAssets.assets`/rotoscope provenance only MaskAdapter; `project.effects` only EffectAdapter | effect_schema.rs, keyframe_schema.rs, transition_schema.rs, audio_schema.rs, mask_schema.rs | Scan of adapter-registered constants | No duplicate owner |
| `project.fonts` un-owned | `merge/mod.rs` keeps `merge_opaque_field("project.fonts")`; no adapter registers the path; TextAdapter docs + Item 9/10 reports defer to Item 14 | merge/mod.rs diff read | ✓ (opaque whole-vec, F-12-class whole-object fail-closed preserved) |
| `clip.details.recordly.*` untouched | No production code parses `recordly`; token appears only in doc comments (caption.rs:24, caption_schema.rs:11-17) | grep `recordly` in `octavius-vcs/src` | ✓ only comments |
| `project.keyframes` (legacy, Item 5 Option 1) untouched; `keyframes_by_clip` unchanged | merge/mod.rs still `merge_keyed_map("project.keyframes", ...)` and `merge_composite_keyframe_tracks`; KEYFRAME_SCHEMA unchanged | diff read | ✓ |
| Atomic registration on failure | `SubsystemRegistry::register` pre-validates, then commits | registry.rs:93-135 | pre-validation before mutation |
| `create_core_subsystem_registry()` ids unique | BTreeMap + duplicate check | above | ✓ |

### 3.2 Item 9 — Captions

| Requirement | Code path | Evidence | Measured |
|---|---|---|---|
| Presence merge; keyed-map; same-record divergent adds → typed conflict | `merge/captions.rs` wrapper over `merge_keyed_map`; production path `merge/mod.rs` step 9 | `opaque_fail_closed.rs:85-97,128`; `caption_adapter_test.rs:147-160` | tests ok |
| Delete-vs-modify keeps modifier | `merge_keyed_map` delete/modify arms | `caption_adapter_test.rs` (deleted vs unchanged → clean) | ok |
| 13 validation rules, Error blocks; Warning advisory | `adapter/caption.rs` violation_checks (`CAPTION_NOT_OBJECT`, `CAPTION_ID_MISSING`, `CAPTION_ID_MISMATCH`, `CAPTION_TIMING_INVALID` ×3 arms, `CAPTION_CONTENT_MISSING`, `CAPTION_WORDS_INVALID` ×4 arms, `CAPTION_WORD_OUTSIDE_CUE` (Warning), `CAPTION_LANGUAGE_INVALID` (Error/Warning), `CAPTION_SCRIPT_INVALID`, `CAPTION_SPEAKER_INVALID`, `CAPTION_STYLE_NOT_OBJECT`) | `caption_adapter_test.rs` validation_rule_codes (13 codes observed via two arms of language rule), gate test, Warning test | ok |
| Word byte-identity incl. Hindi/Hinglish | `json!` literals in test files; verified at byte level with Python (UTF-8 bytes `\xe0\xa4..` = Devanagari; real `कैसा हैं?` sentence) | byte-scan of `caption_adapter_test.rs`, `durability_item9_test.rs` | **real UTF-8 confirmed** (earlier `Get-Content` "?????" was console rendering, not file corruption) |
| recordly cues ride details; adapter must not parse | `CaptionAdapter::read/validate` touch `p.captions` only | test `test_recordly_cue_data_survives_read_and_clone_verbatim`; fresh-process durability | ok |
| Merge clean for disjoint caption keys (branch cap-1 text edit + main cap-main-extra add) | production `three_way_merge` | `durability_item9_test.rs::test_caption_lifecycle_branch_merge_restore_reopen` | passes; merge → reopen asserts both present + words[0] "नमस्ते" |
| Restore byte-identity; rejected candidate leaves persisted state unchanged | `restore_version` + worker reopen | same test's restore phase; `test_rejected_invalid_caption_candidate_preserves_persisted_state` | passes |
| `opaque_fail_closed` upgrade is presence-merge typed conflict, not weakened assertion | `tests/merge/opaque_fail_closed.rs` | manually read and byte-compared pre/post expectations; suite ok | assertion **strengthens** semantics (now `project.captions.cap-diverge` @ ScalarDivergence) |
| No production link between `project.captions` and clip references | nothing in `relationships/*` references captions | grep | ✓ no edges → no relationship conflicts possible |
| `words[]`-union merging not implemented (explicit policy) | caption.rs doc lines 17-27; caption_schema.rs doc; Item 9 report §2/"Known limitations" 2 | read | ✓ policy stated identically in 3 places |
| `plan_restore` for captions is contract-only (no production entry point) | `registry.plan_restore` never called from `src/operations` or `src/lib.rs`; only `adapter/registry.rs:176` calls adapter `plan_restore` | grep `plan_restore(` in `src` | **contract-only confirmed** (F-4) |
| `adapter.merge()` contract-only | production calls `captions::merge_captions` directly in `three_way_merge_accumulate`; `registry.merge` never called from production | grep `reg.merge`/`registry.merge` | **contract-only confirmed** |

### 3.3 Item 10 — Text

| Requirement | Code path | Evidence | Measured |
|---|---|---|---|
| Owns exactly 3 paths; ordinary Text clips on Text tracks | `TEXT_SCHEMA`; tests construct via `make_text_clip` + insert Text track | `text_adapter_test.rs` | ok |
| Fresh-process byte identity incl. Unicode | `durability_item10_test.rs` (worker recomputes hash from disk after reopen) | byte-scan: `test_multiline_rich_text_round_trips_byte_identically` uses real em-dash + Devanagari + 🎉 (`\xf0\x9f\x8e\x89`) | Multiline/Unicode byte-identity test ok; durability ok |
| Disjoint edits (branch `fontFamily` → JetBrains Mono bundled; main `text` edit) merge clean | `merge_details_json` per-key presence | lifecycle test; suite | ok |
| Same-key divergent `text` → typed conflict at `clip.details.text` | `merge_json_object` (prefix "clip.details") | `text_adapter_test.rs`; suite | ok; path asserted exactly |
| `TEXT_SHAPE_INVALID` blocks publication | validate → Error; gate | `test_validation_shape_and_reference_rules` asserts `validate_publication_gate(...).is_err()` | ok |
| `TEXT_FONT_REFERENCE_MISSING` fires only when unresolvable | `text.rs:75-96` bundled (`inter`, `jetbrains mono`) → catalog (`FONT_FAMILIES`) → `project.fonts[].name`/`post_script_name` | "Inter"/"JetBrains Mono" resolvable via bundled list (Inter faces Inter-Regular..Italic; JetBrainsMono-Regular — verified in `bundled.ts` AND native `bundled_fonts.rs`) | Inter & JetBrains Mono resolve with zero false-fire |
| Catalog resolves for shipped families | `fonts_registry` vs TS `data/fonts/*` | **set-equality computed** (section 3.6) | 187 = 189 − {Inter, JetBrains Mono}; **zero drift**; Roboto ✓, Arima Madurai ✓, Open Sans ✓, Poppins ✓ |
| Custom family resolvable via `project.fonts` | `known_text_family` | `test_validation_shape_and_reference_rules` pushes `project.fonts` entry → gate passes | ok |
| Non-string `text`/`fontUrl` blocks | `TEXT_SHAPE_INVALID` | same test | ok |
| Empty/whitespace `fontFamily` legal; missing `fontFamily` legal | `fam.trim().is_empty()` skips reference rule | code read | ✓ |
| Non-Text/Caption clips not subject to reference rule | `matches!(clip.clip_type, ClipType::Text | ClipType::Caption)` | code read | ✓ |
| `FontData` unused import | `durability_item10_test.rs:6` | compiler warning | **F-6** |
| Stale comment ("with the custom font registered in project.fonts", but uses bundled JetBrains Mono) | `durability_item10_test.rs` lifecycle test | read | **F-7 (INFO)** |
| `plan_restore` leaks `before = Null` for added clips | `text.rs:160-171` (`cv.cloned().unwrap_or(Value::Null)`); a clip carrying owned keys absent in `current` produces `FieldChanged{before: Null}` | code read | **F-4** (contract-only, no production entry point) |

### 3.4 Item 11 — Color Grading

| Requirement | Code path | Evidence | Measured |
|---|---|---|---|
| `enabled` presence scalar; `params` recursive presence merge (was whole-object fail-closed) | `merge/grading.rs` (merge_scalar + merge_json_object); production step 9 | diff; `color_grading_adapter_test.rs` `independent_param_subkeys` / `same_key_divergent_params` / `identical_concurrent_param_edits` | ok |
| Semantic upgrade of `opaque_fail_closed` assertion is a strengthening, not weakening | `opaque_fail_closed.rs` (`saturation` → ScalarDivergence at `project.global_grading.params.saturation`) | byte-read | ✓ presence semantics; identical guarantees, finer granularity |
| Independent disjoint sub-key edits (branch highlights + main exposure) merge clean; lifecycle merge → restore → reopen | `durability_item11_test.rs::test_global_grading_lifecycle_branch_merge_restore_reopen` | suite | passes; merged params carry both; restore hash == base hash |
| Lumetri-module shape (basicCorrection + curves arrays) survives byte-identically | durability fixture with nested curves/points arrays; hash over enabled+params | `test_global_grading_byte_identical_across_fresh_process_reopen` | passes |
| Rejected `params = array` / `params = "string"` candidates leave persisted state unchanged | `save_candidate_version` → `write_candidate` → Error gate → discard | `test_rejected_invalid_grading_candidate_preserves_persisted_state`; `test_candidate_rollback_validation_failure_preserves_active` | passes; fresh-process worker re-verifies bytes |
| `GLOBAL_GRADING_PARAMS_NOT_FINITE` arm breadth bounded (nothing panics) | `walk_finite` bounded to depth 8; serde_json `Number` cannot represent NaN/±∞ (`Number::from_f64` returns `None`); adversarial 11-level nesting test passes | `color_grading_adapter_test.rs` (deep nesting); code read | **unreachable from JSON boundary confirmed**; walk is O(atoms≤bounded depth); no panic possible |
| `GLOBAL_GRADING_PARAMS_NOT_OBJECT` blocks | validate → Error; gate | `test_validation_rules_and_gate`; candidate rollback test | ok |
| `enabled` structurally bool — deserialization fails closed before gate | `GlobalGradingState { #[serde(default)] enabled: bool, #[serde(default = "empty_json_object")] params: Value }` | model.rs read; `p.global_grading.enabled` is `bool` | non-bool cannot be deserialized; gate arm (empty `if`) is defence-in-depth only (**F-5**) |
| Sequence-level color space absent from model (nothing invented) | `Sequence{ id,name,duration,fps,canvas,track_ids,background,timebase }` | mod.rs read | ✓ absent |
| `project.fonts` not a LUT registry; LUT delegation documented | color_grading.rs doc; COLOR_GRADING_SCHEMA doc | read | ✓ |
| `clip.applied_effects` untouched (EffectAdapter) | no diffs to effect adapter in Items 9–11 batch | git status | ✓ |
| Merge null-vs-object params fail-closed (no silent drop) | `merge_json_object` type-divergence arm → ScalarDivergence at prefix; target stays ours; conflicts non-empty → publish blocked | traced `merge_global_grading` + `merge_json_object` | **no silent drop** for Null vs Object in either position |
| Clip-level Lumetri (EffectAdapter) not touched; keyframe grading (KeyframeAdapter) not touched | owners disjoint; ColorGradingAdapter owns only 2 paths | ownership scan | ✓ |
| `merge_json_object` mask special-case leaks into grading params bags | `merge/json_object.rs:51-58` | read | **F-2** (see findings) |
| Plan-restore contract-only | no production caller | grep | **F-4** |
| `write()` copies params verbatim without re-checking object | `color_grading.rs` write validates only `enabled` bool | read | acceptable by design (gate re-decides before publish; candidate-project rule); noted |

### 3.5 Cross-cutting

| Requirement | Evidence | Measured |
|---|---|---|
| `validate_publication_gate` = relationships first, then adapters; Error/Fatal block; Warning allowed | `operations/mod.rs:102-127`; `save.rs:36`, `combine.rs:151` call sites | ✓; Warning never blocks |
| Candidate-project rule: active project bit-identical on failure | all 3 candidate-rollback tests + 3 durability rejection tests | ✓ persisted state = base hash |
| Adapter `merge()` contract-only (production calls `merge/mod.rs` directly) | grep `reg.merge`/`subsystem_registry.merge` | zero production callers |
| Independent disjoint edits round-trip; same-key divergent edits → typed conflict | `merge_keyed_map`/`merge_json_object`/`merge_scalar` matrix audit | identical structure to effects/transitions |
| Word-union policy (Item 9) stated | caption.rs doc (lines 17-27), caption_schema.rs (lines 13-18), Item 9 report §2 & limitation 2 | consistent statement; **no word-level union merging exists anywhere** (verified — nothing under `merge/` mentions `words`) |
| Params/curve arrays in grading merge at leaf granularity | arrays compare as leaves; divergent same-leaf arrays → ScalarDivergence at that leaf; curves `rgbCurves` byte-identity via sha256 tests | ok |
| F-12 preserved open | `resolve_merge_conflicts` still applies only `"track"`/`"clip"` arms (`merge/mod.rs`); relationship re-validation unchanged; **caption/grading conflicts have entity_type `project` (via `merge_keyed_map`) / `clip`-with-project-id (via `merge_json_object`) and are application-no-ops** | **F-1 (MEDIUM)** — detailed below; not remediated by Items 9/10/11 (intended) |
| F-13 preserved open (write_order-10 tier) | measured order-10 members: **audio, clip_transform, caption, color_grading, effect, keyframe, mask, transition, text = 9** (F-13 said "six" at Items 6/7/8 time; tier grew 6→9) | preserved, grown; unchanged risk class |
| F-11 preserved open | no Item 9/10/11 diff references F-11 | preserved |
| `project.fonts` opaque whole-vec fail-closed | `merge/mod.rs` unchanged line | ✓ (documented for Item 14) |
| Legacy `project.keyframes` merge untouched | `merge/mod.rs` routes through `merge_keyed_map("project.keyframes")` | ✓ (Item 5 Option 1 intact) |
| No effectMasks changes (EffectMaskScope = EffectAdapter) | no diff to effect/mask adapters in this batch | ✓ |

### 3.6 Bundled-font mirror drift (explicit re-check)

| Source | Result |
|---|---|
| `apps/editor-ui/src/features/editor/data/fonts/bundled.ts` | 6 faces: Inter Regular/Medium/SemiBold/Bold/Italic + JetBrainsMono-Regular → families **{Inter, JetBrains Mono}** |
| Native renderer `evaluation/src/text_renderer/bundled_fonts.rs` | same 6 faces (`INTER` 5 faces, `JETBRAINS_MONO` 1 face); families **{Inter, JetBrains Mono}** |
| `text.rs::BUNDLED_FAMILIES` | **{"inter", "jetbrains mono"}** — exact match |
| TS catalog `data/fonts/**` distinct `family:` values | **189** (incl. the 2 bundled) |
| Rust `fonts_registry` `FontFamilyDef` distinct `family:` values | **187** — computed set difference = **exactly {Inter, JetBrains Mono}**, i.e. Rust catalog = TS catalog − bundled, **zero drift**; Roboto ✓, Arima Madurai ✓, Open Sans ✓, Poppins ✓ all present |
| Custom via `project.fonts` | resolvable by `name` **or** `post_script_name`, case-insensitive (test pushes `NoSuchCustomFont12345` → gate passes) |

**Full drift list: NONE.** The mirror remains *by inspection* (no coded check); this audit verified today's state, not the sync mechanism. Documented drift risk carried forward (Item 10 limitation 4).

### 3.7 `GLOBAL_GRADING_PARAMS_NOT_FINITE` unreachability (confirmation requested)

Confirmed unreachable through any serde_json-derived `Value::Number` (NaN/±∞ cannot be represented; `Number::from_f64` → `None`). The arm is reachable **only** through adversarial in-memory construction (`f64::NAN` into a hand-built project is impossible to deserialize, but `validate()` could still be called on a project built via struct literals — except the struct itself cannot hold a non-finite `f64` either, since `params` is `Value::Number`). Net: dead-but-harmless defence-in-depth; `walk_finite` bounded to depth 8; no panic, no unbounded recursion (adversarial 11-level test passes). Pervasive-comment honestly documented in Item 11 report §3/limitations.

### 3.8 `opaque_fail_closed` assertion upgrades (semantics check, not assertion-weakening)

`tests/merge/opaque_fail_closed.rs`:
- `project.captions.cap-diverge` + `ConflictKind::ScalarDivergence` — matches `merge_keyed_map`'s both-adds-diverge arm (caption records compared by `==`); **the assertion tests the stricter presence semantics, not a relaxation.**
- `project.global_grading.params.saturation` + `ScalarDivergence` — matches `merge_json_object` both-modified-divergent scalar leaf arm; enabled intact; fail-closed guarantee identical, granularity finer. Both verified against merge source, not just the test text.

---

## 4. Findings (numbered; no scope expansion; nothing fixed)

**F-1 — MEDIUM — Resolutions for caption/grading conflicts are *silent no-ops* at application time (F-12 class, preserved).**
`resolve_merge_conflicts` (`merge/mod.rs`) applies only `"track"`/`"clip"` entity arms. (i) Caption conflicts created by `merge_keyed_map` carry hardcoded `entity_type = "project"` (`merge/json_object.rs:172,182,190,204`) → no arm → no-op. (ii) Grading-param conflicts created by `merge_json_object` carry hardcoded `entity_type = "clip"` with `entity_id = project id` (`merge/json_object.rs:75,86,93,111,124`) → the `"clip"` arm does `theirs.clips.get(project_id)` → `None` → `resolved.clips.remove(project_id)` → **no-op**. Both pass `validate_resolution_completeness` (ScalarDivergence allows KeepOurs/KeepTheirs), re-validation passes (captions/global_grading have no relationship edges), and `save_merge_commit`'s gate passes (values are valid) — so **a user choosing `KeepTheirs` for a caption or grading-param conflict gets `ours` published silently, reported as success.** `KeepOurs` is behavior-neutral. Fail-closed on merge without a resolution map; silently wrong with one. **This is the F-12 class preserved deliberately** — explicitly not fixed, not closed, not accepted. Not a regression: before Items 9/10/11, project-scope opaque conflicts (background/folders/fonts) had exactly the same dead-end. Must surface at the F-12 decision gate; recommend the next gate either (a) adds arms keyed on `path` (e.g. `project.captions.*`/`project.global_grading.*`), or (b) forbids resolutions for these entity types with an explicit error. **Do not interpret any green build as this being solved.**

**F-2 — LOW — `merge_json_object` mask special-case leaks a hardcoded `clip.details.*` prefix into every object bag, including grading params.**
`merge/json_object.rs:51-58`: any object with a top-level `masks` or `maskAssets` key routes into `merge_mask_bag` with prefix fixed to `clip.details.masks.masks` / `clip.details.maskAssets.assets`, regardless of the caller's `path_prefix`. For a grading params bag containing `masks`, conflicts would be path-scoped to `clip.details.masks.masks.*` (mislabeled), and mask-bag (ordered, id-identity) semantics would be applied to a Lumetri bag. latent (no model path produces `global_grading.params.masks` today; effect params have the same exposure). The helper is shared by clip details (intended), effect params, and grading params (unintended). The `masks`/`maskAssets` split should be parameterized by `path_prefix` or hoisted out of the generic JSON bag merger. **Not a product defect today; becomes one the moment a grading module emits a `masks` key.**

**F-3 — LOW — Entity-type / entity-id labeling on merge conflicts is inaccurate for nested/project scopes.**
`merge_json_object` hardcodes `entity_type = "clip"` for all conflicts it raises (including grading params with `entity_id = project id`). Cosmetic today (resolution application covered by F-1), but the labels are what `resolve_merge_conflicts` and any future resolution UX match on; mislabeled labels make the F-1 no-op silent instead of detectable. Related doc-level nits with the same root: the durability Item 11 `global_grading` adapter merge passes `project id` as `entity_id` down through the JSON bag merge. Documented, unfixed.

**F-4 — LOW — `TextAdapter::plan_restore` leaks `before = Null`; `plan_restore` is contract-only everywhere.**
`text.rs:160-171`: a clip present in `target` with owned keys but absent in `current` yields a `FieldChanged{before: Null, after: Some(..)}` rather than `RestoreMutation::EntityAdded`. Same pattern in `color_grading.rs:119-127` (`unwrap_or(Value::Null)`), though unreachable there in practice (`read()` always emits both `enabled` and `params`; `cur`/`tgt` always `Some`). Caption `plan_restore` correctly uses `EntityAdded`/`EntityRemoved`/`FieldChanged` with present values. **No production caller of `plan_restore` exists anywhere in `octavius-vcs`** (`grep`: only `adapter/registry.rs:176` and tests) — contract-verified for all three items, consistent with the contract-only `adapter.merge()` situation. Residual continues to be tracked.

**F-5 — INFO — Dead validation arm in `ColorGradingAdapter::validate`.**
`color_grading.rs:146-148`: `if !p.global_grading.enabled { /* disabled: params may be anything legal */ }` — empty body, no-op; comments claim adversarial rejection but the arm does nothing (there is also nothing to reject — `non-bool enabled` is unrepresentable; `params` type is checked by the very next arm). Misleading in audit reading; no behavioral effect.

**F-6 — INFO — Compiler warning in Item 10 durability test.**
`tests/durability_item10_test.rs:6` — unused import `FontData`. The only `cargo` warning in the Item 9/10/11 sources. Noise; zero functional impact; suite is green.

**F-7 — INFO — Stale comment in Item 10 durability test.**
`tests/durability_item10_test.rs` lifecycle test claims "Branch: switch the text clip to a **custom font family (with the custom font registered in project.fonts)**" — implementation switches to **bundled JetBrains Mono**, not a custom registered font. Comment drifted from code; the test itself is valid. (The custom-`project.fonts` path is covered separately in `text_adapter_test.rs`, so no coverage gap.)

**F-8 — INFO — `GLOBAL_GRADING_PARAMS_NOT_FINITE` arm is intentionally unreachable (confirmed, not a defect).**
See §3.7. The arm can never fire on any deserialized `Value`; `walk_finite` bounded to depth 8; deep-nesting adversarial test passes. Kept as documented defence-in-depth (Item 11 report §3, §6 limitation 2). **Caveat for future editors: this bound (8) silently *stops* violation generation past depth 8 rather than reporting depth violations — acceptable; do not "upgrade" it into a panic path.**

**F-9 — INFO — manifest-lite (`schema/project_schema.rs`) drift vs adapter schemas, and an inexact Item 11 claim.**
(i) `PROJECT_PROPERTIES` lists `project.captions`/`project.global_grading` with `since_schema: 1` while the adapter schemas declare `since_schema: 2` — hand-synced manifest with no coded check ("manifest-lite manual sync", Item 11 report §4 Modified). (ii) Item 11 report claims `project.global_grading` entry "Opaque → PartiallySupported (commented …)" — the support level was indeed changed, but **no annotation comment was added** (annotations were added for `project.captions` (Items 9) and `project.effects` (Item 4) only). Claim inexact; effect nil (parallel, non-authoritative registry used only by `manifest.rs::generate_coverage_report`). It also still claims `since_schema: 1` and `MergePolicy::Singleton` for grading. **F-13-adjacent hygiene, out of scope.**

**F-10 — INFO — `project_schema.rs`/`clip_schema.rs` manifest-lite duplicates adapter-owned paths by design but is easy to misread.**
Manifest-lite (`CLIP_PROPERTIES`/`PROJECT_PROPERTIES`/`CORE_PROPERTIES`) duplicates `clip.details.volume`, `clip.details.fadeInMs/fadeOutMs`, `clip.applied_effects`, `project.captions`, `project.effects`, `project.global_grading`, etc. across one shared document set, while the authoritative ownership registry (adapters) is single-owned. Anyone reading `manifest.rs` alone could conclude adapters double-own. Discrepancy is known/documented ("manifest-lite manual sync"); **adapter registry remains the sole authority** and factory panics prevent duplication there. Flag for documentation hygiene only.

**F-11 — INFO — Durability hash scope is entity-local, not whole-project.**
`durability_item9_test.rs` hashes `{captions, recordly}`; `durability_item10_test.rs` hashes text clips' five detail keys; `durability_item11_test.rs` hashes `{enabled, params}`. Whole-project byte identity (e.g. track ordering, clip ids, keyframe projections) is **not** asserted anywhere in Items 9–11 fresh-process proofs — same methodology as Items 6/7/8 and accepted as adequate; recorded here as the boundary of what "byte-identity" means for this consolidation. Recovery of the *stale* one-line cached claim "hash computed from a value that never changes": checked — each `canonical_entities` genuinely varies with the saved project (fixtures differ before/after merge; lifecycle asserts merged values explicitly). **No trivially-true hash.**

**F-12 — INFO (preserved) — F-12 (project-scope DanglingReference dead-end) and F-13 (order-10 tier crowding) remain open and deliberately unremediated.**
F-12 confirmed live at exactly the expected location (`merge/mod.rs` resolution arms; relationship re-validation re-fails). F-13's tier is now **9 adapters** (was 6): audio, clip_transform, caption, color_grading, effect, keyframe, mask, transition, text — corrected count for the tracker. Neither is closed by this consolidation; **no item here may be described as fixing them.**

**F-13 — INFO — Reports' minor numeric/textual mismatches vs measurement.**
Item 11 report "44+ binaries" → 47 measured. Item 11 report "since_schema 2" for caption/grading/text schemas ✓ true. Item 11 report "annotated" `project_schema` claim inexact (F-9). Item 10 report "324 vcs" was correct at its own checkpoint (qualified). Item 9 report "vcs 312" correct at its checkpoint. The audit directive's "416 vcs-agnostic" figure irreproducible (see §2.1). None affect correctness.

**F-14 — INFO — Caption gate: `Warning` path is untested end-to-end (only `Error` paths are).** `CAPTION_WORD_OUTSIDE_CUE` (Warning) is asserted at adapter level; no test asserts a Warning-only project **passes the production publication gate** explicitly. Gate code proves Warning does not block (`operations/mod.rs`), so the behavior is correct by construction, but the "Warning stays advisory" clause is verified by code, not by a test named for it. Not a gate hole.

**F-15 — INFO — `ColorGradingAdapter::write` does not re-check `params` objectness.**
Non-object `params` is copied verbatim into the candidate; safety comes from the post-write gate (`write_candidate` → `validate_all` → Error → discard) and `validate_publication_gate` at commit time in every production save path. `write()` validates only `enabled`. Same shape as every other adapter (gate is the arbiter); noted for completeness, not a defect.

---

## 5. What could NOT be honestly verified

1. **Runtime UI truth.** Byte-identity through the editor/preview path (TypeScript `UPDATE_CLIP.details` writer) is out of scope; this audit covers the Rust engine + file format only.
2. **Production reducer-level caption/grading flows.** No caption/grading reducer commands exist (TS screen-record path is external to this workspace); durability proofs use synthesized adapters' candidates, which is the documented methodology and identical to Items 6/7/8. End-to-end caption *template commands* are unverified — acknowledged (Item 9 report known-limitation #3).
3. **`text`/`fontUrl` end-to-end against the native text renderer.** `neur_evaluation::text_renderer::bundled_font_faces` coverage is read, not executed; Inter/JetBrains Mono rendering byte equality is not exercised by this audit.
4. **Future mirror drift.** `BUNDLED_FAMILIES`↔`bundled.ts`↔native faces equality is a one-time measurement; no continuous check exists; recurrence cannot be prevented.
5. **Merge-base edge cases for caption/grading in three-way histories** beyond the two covered lifecycle tests (empty-root base, cross-branch caption deletion vs modification with concurrent add) — presence matrix proven by code and `opaque_fail_closed`/merge matrix tests, not by exhaustive combinatorial run here.
6. **F-12/F-13 end-state.** Preserved open; their user decision (resolution arm vs dead-end documentation; tier scheduling) is outside this audit and remains the protecting gate's output.
7. **The single audit file itself is untracked** (as is the entire `maintenance_documentation/` folder); its commit/push/non-commit state was not decided by this audit.

---

## 6. Residuals for the next gate (do not expand this audit's scope when acting on them)

1. **F-12 decision** — decide: resolution arm for project-scope `DanglingReference`/`ScalarDivergence` conflicts (path-keyed application for `project.captions.*`, `project.global_grading.*`, `project.effects.*`, `clip.details.*`-anchored conflicts), or explicit documented user-facing dead-end. Until decided, **no Items 9/10/11 merge-conflict path involving a `KeepTheirs`/`Ours` choice is safe to rely on in the app.** (F-1/F-3)
2. **F-2** — parameterize the `masks`/`maskAssets` special case by caller `path_prefix`, or exclude it from the generic JSON-object bag merger (hoist to details-merge call sites).
3. **F-4** — bind `plan_restore` to a production entry point, or delete/rename it as contract scaffolding; fix `before = Null` semantics for `EntityAdded` disguised as `FieldChanged`.
4. **F-13** — re-schedule A3 against the now-9 order-10 adapters; decide tier ordering before Item 12 lands.
5. **F-5/F-6/F-7** — trivial cleanups bundled into the next touch (empty `if`, unused import, stale comment).
6. **F-9** — if `manifest-lite` is retained, add a coded sync check or a "parallel registry, advisory only" banner in `manifest.rs`; otherwise retire it.
7. **F-14** — add one Warning-passes-gate test per Warning-coded rule (`CAPTION_WORD_OUTSIDE_CUE`).
8. **F-15** — consider re-validating `params` objectness inside `ColorGradingAdapter::write` as cheap defence-in-depth (already enforced by gate; optional).
9. **Word-merge policy (Item 9, explicit requested statement):** concurrent same-cue edits fail closed as typed conflicts at caption-key granularity; `words[]`-union merging is **deliberately unimplemented** and would be an explicit product decision. To be re-affirmed or revised at Item 14/Product checkpoint, not by engineering default.
10. **`project.fonts`** remains un-owned, opaque whole-vec, fail-closed; Item 14 owns the decision. Do not let Item 12/13 reach for it.
11. **Fresh-process proof extension** (if the next gate wants stronger assurance): extend `canonical_entities` to a whole-project canonical hash for items 10/11; methodology already exists.
12. **Compiler surface:** keep the tree at **zero** `cargo` warnings on Items 9/10/11 sources (currently one: F-6).

---

## 7. Directive-comparison summary (what the instruction sheet predicted vs what was measured)

| Directive claim to verify | Measured result |
|---|---|
| 569/0; 338 vcs; 219 core; 12 format | **EXACT MATCH** |
| Line scan: 0 >400 violations; 7 grandfathered warnings | **EXACT MATCH** (164/157/7/0) |
| `caption.rs` ≤ 250 | 248 ✓ |
| `color_grading.rs` ~186; `grading.rs` ~38 | 186 ✓ / 38 ✓ |
| 6–8 adapter test files pinned to 13 | **9 files** (exceeds) |
| `create_core_subsystem_registry()` only production registration site | ✓ (grep clean) |
| 13 adapters; duplicate ids/paths panic | ✓ |
| Path ownership disjoint across all 13 | ✓ (scan + passing registry construction) |
| Word-merge policy statement | **present, consistent** |
| Bundled drift | **none** (set-equality; full drift list = ∅) |
| `GLOBAL_GRADING_PARAMS_NOT_FINITE` unreachability | **confirmed** |
| `project.fonts` opaque whole-vec fail-closed | ✓ unchanged |
| F-12/F-13 preservation | ✓ preserved (F-12 live; F-13 grown to 9) |
| `opaque_fail_closed` upgrades are presence-merge typed conflicts | ✓ verified against merge source |
| Items CI: captions count 13; text 8; grading 10; durability 4×3; one fresh-process proof each | **all exact** |
| Suite claim "569 passed; 0 failed" | **569/0 exact** |
| Item 11 "44+ binaries" | 47 measured (F-13 of findings) |
| `project_schema.rs` grading entry "PartiallySupported **with annotation**" | level changed; **annotation absent** (F-9) |
| "416 vcs-agnostic" | **irreproducible** (§2.1) |

---

## 8. Git attestation

`git log --oneline -1` → `189f806e`; `git diff --cached --name-only` → empty; `git status --short` → 76 entries (` M` modified / `??` untracked), none staged. No `git add`/`commit`/`push`/`reset`/`rm` was performed by this audit. `rust/` was not edited; the repository config untouched. The pre-existing uncommitted Items 6/7/8 remediation + Items 9/10/11 working tree is exactly as found.

**This audit declares no acceptance. Items 9, 10, 11 are "implemented, independently audited — no CRITICAL/HIGH findings; advisories F-1 through F-15 listed above; acceptance remains the user's decision."**

---

## Post-Audit Remediation Addendum (2026-11-09, later same day)

**Role of this section:** records the state of the remediation work that followed this audit. It does not re-audit the whole scope and it does not declare Items 9/10/11 accepted — it amends the record where this audit's findings were acted on, so the document and the working tree no longer disagree (as noted by the user's conditional acceptance review).

### Severity reclassification (user decision, this review)
- **F-1 reclassified MEDIUM → HIGH, acceptance-blocking.** The invariant at issue: a successful conflict resolution must apply the user's selected resolution. On caption (entity_type = "project") and grading (entity_type = "clip" with entity_id = project id) conflicts, selecting KeepTheirs silently kept ours. Phase-2 semantics had the same latent shape for every scope outside track/clip; Items 9–11 added new live instances.

### Remediation delivered (this session)
- **F-1 (HIGH) — path-aware resolution.** esolve_merge_conflicts now applies the chosen side at the conflict's *own path* instead of dispatching on entity type alone:
  - flat project keyed maps — project.captions.<id>, project.effects.<id>, project.keyframes.<id>, project.transitions.<id> (insert/remove keyed value from chosen side);
  - whole-value project bags — project.folders/fonts/uploads/assets/markers/background and root scalars (project.name, project.root_sequence_id);
  - project.global_grading.enabled (scalar) and project.global_grading.params (whole-value for root type-divergence) or any nested sub-key (recursive dotted path, literal-remainder fallback for dotted keys);
  - sequences (sequence, sequence.name|duration|fps), media assets (media_asset, media_asset.name), timeline markers (	imeline_marker, 	imeline_marker.label|time_ms), UI work-area marks (ui.markIn|markOut);
  - track/clip-typed conflicts keep the Phase 2 accepted wholesale-replace arms;
  - **everything else → explicit ResolutionError::UnsupportedResolutionScope** — the caller (combine_branches) publishes nothing, refs and working state unchanged. This closes the silent-ours hole for keyframe_track, mask/rotoscope, project.relationships (F-12), ordering and temporal kinds, without inventing unaccepted resolution semantics for those families.
- **F-3 — conflict metadata corrected.** merge_json_object now takes an explicit entity_type parameter; clip details/effect params conflicts are "clip", project.global_grading.params.* conflicts are "project" (they no longer masquerade as clip conflicts keyed by the project id).
- **F-2 — masks special-case scoped to its actual owner.** The masks/maskAssets dedicated merge now applies only when merging the clip details root (path_prefix == "clip.details"), and the inner conflict prefix is derived from the caller's prefix (ormat!("{}.{}.{}", path_prefix, key, inner)) instead of the hardcoded clip.details.masks.masks / clip.details.maskAssets.assets. A masks key inside project.global_grading.params or effect params now merges under ordinary presence rules; clip.details.masks.masks behavior is unchanged (verified by mask_merge_test, 10/10, and mask_adapter_test, 6/6 — corrected per re-audit F-7).
- **F-14 — warning-only gate test added** (esolution_inner_test::warning_only_caption_rule_does_not_block_publication_gate): CAPTION_WORD_OUTSIDE_CUE (Warning) is produced, and alidate_publication_gate returns Ok.
- **F-10 — manifest-lite (schema/manifest.rs) now carries an explicit "ADVISORY ONLY — NOT AUTHORITATIVE" header** pointing at the adapter registry as the sole authority. Full synchronization check remains deliberately deferred (see F-9 note).
- **F-13/A3 — resolved by documented invariant.** Measured write() analysis of all 9 tier-10 adapters shows zero reads of tier-10 peer outputs; DuplicateSchemaPath rejection at registry build is the enforcement; stable tier sort preserves deterministic registration order. Documented in PHASE_3_F4_F13_ARCHITECTURE_DECISIONS.md. A3 closes as addressed-by-analysis; re-open trigger defined (adapter ever reads a tier-10 peer's uncommitted write → dependency declaration or re-tiering required).
- **F-4 — decision recorded, not resolved by assumption.** merge()/plan_restore() are confirmed contract-only (no production dispatcher). Decision request with three options documented in PHASE_3_F4_F13_ARCHITECTURE_DECISIONS.md — user's call.

### Incident note (working-tree integrity self-check)
During this remediation, `src/merge/mod.rs` was transiently corrupted by a scripted edit (line endings of all but the final newline were stripped). Recovery details, plainly stated:
- The reconstructed file was compared against a **transient local backup copy** (whitespace-normalized) by the implementer; the claim of content-identity modulo the `resolve_scope.rs` split therefore rests on that local comparison, not on in-repo evidence — any reader of this record may treat the byte-identity claim as unverifiable hearsay, and should.
- The independently-measurable state, verified fresh by both implementer and the independent re-audit: the file compiles from scratch, exactly 3 `pub fn` items, every `resolve_scope`/`ScopeOutcome`/`UnsupportedResolutionScope` reference resolves, line count 352 (= scan warning tier), **578 passed / 0 failed** at reconstruction time.
- The independent re-audit (`PHASE_3_ITEMS_9_10_11_REMEDIATION_REAUDIT.md`) evaluated the file fresh and found it coherent with no observable integrity effect. This is the record; the byte-identity claim beyond it is superseded by the re-audit's independent evaluation.

### Re-audit outcome (independent, 2026-11-09)
The remediation delta was independently re-audited: **PASS WITH ADVISORIES** (see `PHASE_3_ITEMS_9_10_11_REMEDIATION_REAUDIT.md`). All claimed measurements reconciled exactly (578→ subsequently +1 refs-unchanged test added by the implementer after re-audit F-9; suite 579/0). Implementation attribution corrected: `mask_merge_test` = 10/10, `mask_adapter_test` = 6/6. Honest advisories to carry forward: (a) the F-1 fail-closed change is a **product-visible behavior change** for every non-track/clip conflict family — it must be accepted consciously, not merely "verified"; (b) publication-gate re-validation is on the production path (`save_merge_commit`), not inside `resolve_merge_conflicts` — direct in-memory callers bypass it (pre-existing contract shape); (c) failed-resolve HEAD/refs-unchanged property is now **test-pinned** (`resolution_scope_test::failed_resolution_leaves_head_and_persisted_project_unchanged`); (d) `combine.rs:127` discards the specific `ResolutionError` — generic `Conflict` diagnostics, not a correctness issue; (e) "`masks` key inside grading params presence-merges" is code-verified only (no dedicated test); (f) caption delete-vs-modify KeepOurs remove-path is code-verified only.

### New/changed tests
- 	ests/resolution_scope_test.rs (new, engine lifecycle): caption divergence KeepTheirs / KeepOurs / delete-vs-modify resurrect — each verified after a **repository reopen** against persisted bytes; grading nested-params divergence KeepTheirs / KeepOurs (disjoint sub-key preserved), nested delete-vs-modify (KeepTheirs removes the sub-key) — each verified after reopen; grading_params_type_divergence_applies_whole_value_for_chosen_side (in-memory; object-vs-array can never enter committed history — the publication gate rejects array params at save, see color_grading_adapter_test::test_validation_rules_and_gate).
- 	ests/resolution_inner_test.rs (new, in-memory + gate): whole-params arm both directions; keyframe_track conflict → explicit UnsupportedResolutionScope rejection (F-1 minimum-safe alternative); warning-only caption publication gate (F-14).
- Registry/legacy suite unaffected: **569 → 578** (+9; after re-audit an additional refs-unchanged test was added → **579**). opaque_fail_closed.rs unchanged; mask_*.rs unchanged (mask_merge_test 10/10, mask_adapter_test 6/6 — attribution corrected per re-audit F-7); 9 adapter test files assert 13 adapters. After the F-9 test lands, track/clip or caption/grading files are not re-hashed by the suite — registry-count pin remains 13.

### Still open / by decision (unchanged)
- **F-4** (user decision, see PHASE_3_F4_F13_ARCHITECTURE_DECISIONS.md); **F-12** (project-scope DanglingReference — now fails closed explicitly instead of silently publishing; the resolution-arm design choice remains the user/architecture call); Items 9/10/11 **not** declared accepted by this addendum; commit authorization still absent (HEAD 189f806e, working tree uncommitted).