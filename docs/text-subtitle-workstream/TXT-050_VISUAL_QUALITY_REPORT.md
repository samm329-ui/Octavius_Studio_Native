# TXT-050 — Text & Subtitle visual quality correction

Status: **scoped defects fixed and visually re-tested; not full subsystem qualification**

`VERDICT: PASS` for the three reproduced defects below. This is not a blanket PASS for every
typography quality dimension. The unqualified areas are listed explicitly at the end.

## Defects reproduced and corrected

### 1. Requested faces resolved to a different file

**Observed failure before the fix**

The editor described faces twice: family-level `FONT_DEFINITIONS` advertised weights/italics, while
the actual files live in the per-face `FONTS` catalog. The preview loaded a family's base file and let
CSS synthesize or substitute the requested weight/italic. The export snapshot independently guessed
Google Fonts URLs. The native `FontStore` accepted the resulting mismatch.

A native frame that requests Poppins 900 Italic with only the Regular face registered renders upright
thin text. A frame using the exact `Poppins-BlackItalic.ttf` renders a genuinely heavy, slanted face:

![Missing vs exact Black Italic](evidence/frames/face-missing-900-italic.png)
![Exact Black Italic](evidence/frames/face-exact-900-italic.png)

**Correction**

- One exact-resolution contract in `font-faces.ts`: family + numeric weight + style resolves to a
  concrete `postScriptName` and URL. No nearest-weight result is returned by `findCatalogFace`.
- Browser loading uses that URL and real weight/style descriptors (`ensureCatalogFace`,
  `ensureTextFaces`). A failed exact load is reported as `false` and evicted from the load cache
  instead of being remembered as a success.
- The picker lists only faces that have a real asset; the text family picker, weight selector, face
  selector, format toggles, properties panel, caption preview, floating font picker, boot preload and
  export snapshot all resolve through the same catalog.
- The export snapshot no longer invents an `ofl/...` URL for a missing face; it registers the exact
  per-face catalog URL.

The three Poppins italic weights are materially distinct at the same canvas size. The native test
rendered 700, 800 and 900 through the production evaluator and text renderer; all three are slanted
and show a real increasing weight ramp:

![Bold, ExtraBold and Black Italic](evidence/frames/face-exact-700-italic.png)
![ExtraBold Italic](evidence/frames/face-exact-800-italic.png)
![Black Italic](evidence/frames/face-exact-900-italic.png)

### 2. Background selected "off" still rendered a white box

**Observed failure before the fix**

The background preset wrote `boxBackgroundEnabled: false` and cleared `wordBackgrounds`, but the
reducer shallow-merges `details` and the patch never cleared the legacy `wordBoxes` map. The browser
preview does not read `wordBoxes`; the native evaluator does, and it treated each entry as an active
white per-word background. The control therefore showed OFF while native output painted white boxes.

Frame before the no-background patch (legacy map still present):

![Stale per-word background](evidence/frames/box-stale.png)

Frame after the patch (`wordBoxes: {}`):

![Background removed](evidence/frames/box-after-preset.png)

**Correction**

`buildPresetDetails` now emits an explicit empty `wordBoxes` map in addition to clearing
`wordBackgrounds`, effects and the canonical box fields. The reducer's shallow detail merge means the
empty map is an intentional replacement, not a no-op. The test-free background case now renders
without white rectangles.

### 3. Italic/font-face selection was unreliable

The face selector now only offers actual catalog faces, and selecting a face loads that file. The
former `FONT_DEFINITIONS` style flag is no longer used to imply an asset that does not exist. For
example, Inter correctly offers Regular Italic but not Bold Italic. On Poppins, Bold Italic,
ExtraBold Italic and Black Italic resolve to three different files.

### 4. Baseline typography and effect raster quality

The first face-only frames covered clean fill rasterization but not outlines, shadows, word spacing
or font-driven layout. A controlled effect frame now exercises the canonical `effects.stroke` and
`effects.shadow` layers with the exact Poppins Black Italic face on a dark canvas:

![Outline and shadow](evidence/frames/effect-outline-shadow.png)

The frame shows a uniform blue outline, a soft shadow with no banding or rectangular layer bounds,
crisp glyph coverage, no clipping, and a correct italic weight. Measured white-ink gaps between the
three words are 18 px and 25 px, which matches the same font's Pillow measurement of 18 px and
24 px within subpixel rounding.

That valid evidence exposed an error in the **first effect harness run**, not in the renderer: the
harness supplied no `TextMeasurer`, so layout used the 0.6em-per-character heuristic while paint
used the real font. It produced word widths of 403.2/57.6/345.6 px (7, 1 and 6 characters × 57.6)
and an apparent 64 px gap. Production call sites (`runtime/src/pipeline.rs`, `job.rs`,
`bake_job.rs`) pass the shared font store as the measurer. The harness now passes the same mutable
`Arc<FontStore>` into both evaluation and rendering, and the regenerated frame has matching spacing.
This was a test-evidence defect, not a product regression.

## Render-evidence method

The evidence is produced through the real native evaluation and rendering entry points:

1. `ner_evaluation::clip_eval::evaluate_clip` evaluates normal `Text` clips (no test-only renderer).
2. `ner_evaluation::text_renderer::render_text` draws onto a 1280×720 RGBA canvas using the production
   Skia path and, where applicable, its existing fallback route.
3. A small Rust example (`rust/export/crates/evaluation/examples/text_quality_frames.rs`) writes the
   seven raw PNGs under `docs/text-subtitle-workstream/evidence/frames`. It supplies the same
   `Arc<FontStore>` to the evaluator and renderer, so metrics and paint cannot drift apart.
4. The supplied fonts are the exact per-face files referenced by the editor catalog (Poppins Regular,
   Bold Italic, ExtraBold Italic and Black Italic).

The first evidence run clipped the glyph tops because the harness placed top-left text at `(0, 0)`;
that was an evidence-harness placement error, not a product finding. The harness was corrected to
the safe area (`x=220, y=240`) and all frames were re-rendered. The final images have no clipped
glyphs.

Visual inspection of the final frames found:

- Missing requested face: upright, thin/regular, upright letterforms.
- Exact face: heavy strokes, true italic letterforms, clean antialiasing, no clipping.
- 700 → 800 → 900: visible and consistent stroke-weight progression; all three slanted.
- Stale background: white per-word rectangles; after the patch: no rectangles and readable text.
- Outline/shadow: uniform outline, soft shadow, no banding or box-shaped layer bounds, sharp fill.
- Spacing: 18/25 px white-ink gaps, matching Pillow's 18/24 px for the exact font.
- No visible glyph halo, blurred antialiasing, broken shape or baseline collision in the final frames.

## Automated verification

Commands and results from this working tree:

| Check | Result |
| --- | --- |
| `npm exec tsc -- --noEmit --incremental false` (editor UI) | passed, no diagnostics |
| `node --import tsx --test tests/txt050-face-and-box-integrity.test.ts tests/txt046-control-decoupling.test.ts` | 10 passed |
| `npm test` (editor UI, full suite) | 4214 total, 4211 passed, 1 failed, 2 skipped |
| `node --import tsx --test tests/diff-based-undo.test.ts` (isolated rerun) | 3 passed; benchmark 3.59 ms |
| `cargo test -p ner-evaluation --lib text_renderer --offline --target-dir D:\octavius-tauri-target` | 86 passed |
| `cargo run -p ner-evaluation --example text_quality_frames --offline --target-dir D:\octavius-tauri-target` | exit 0; six PNGs written |

The one full-suite failure was the timing assertion in `diff-based-undo.test.ts` (19.691 ms against a
10 ms bound) while the Rust suite was compiling in parallel. It passed in isolation at 3.59 ms with
the same source. It is recorded here as an environment-contention flake, not silently omitted.

The new contract test covers: distinct URLs for 700/800/900 italic, exact snapshot registration,
real-face picker contents, and clearing both per-word carrier maps. The existing TXT-046 toggle
contract and the native renderer's 86 text tests remain green.

## Owned-files record for this slice

Modified or created by this workstream:

- `apps/editor-ui/src/features/editor/utils/font-faces.ts` (new authority; recursive family
  normalization, postscript-name weight/style parsing, no nearest-weight lookup)
- `apps/editor-ui/src/features/editor/utils/fonts.ts` (exact browser face loading and caching)
- `apps/editor-ui/src/features/editor/editor.tsx` (boot preload of real faces)
- `apps/editor-ui/src/features/editor/panels/components/text-section.tsx` (face-aware picker and loads)
- `apps/editor-ui/src/features/editor/panels/components/format-section.tsx` (loads exact toggled face)
- `apps/editor-ui/src/features/editor/control-item/floating-controls/font-family-picker.tsx` (exact face
  on secondary family picker)
- `apps/editor-ui/src/features/editor/control-item/floating-controls/text-preset-picker.tsx` (clears
  both per-word box carriers)
- `apps/editor-ui/src/features/editor/panels/text-properties-panel.tsx` (per-word face loading)
- `apps/editor-ui/src/features/editor/panels/caption-preview.tsx` (preview face loading)
- `apps/editor-ui/src/features/editor/render/export/snapshot.ts` (exact face asset registration)
- `apps/editor-ui/tests/txt050-face-and-box-integrity.test.ts` (new contract tests)
- `rust/export/crates/evaluation/examples/text_quality_frames.rs` (new frame harness)
- `docs/text-subtitle-workstream/evidence/fonts/*.ttf` (the four supplied face files used as evidence)
- `docs/text-subtitle-workstream/evidence/frames/*.png` (seven generated frames, including outline/shadow)
- `docs/text-subtitle-workstream/TXT-050_VISUAL_QUALITY_REPORT.md` (this report)

Existing uncommitted work from other workstreams was preserved. No commit, branch, reset, stash or
clean operation was performed.

## Change ledger

| Area | Change | Why |
| --- | --- | --- |
| Face resolution | Per-face lookup is now the only editor/export contract for weight + italic. | The old family-level flag could claim a face with no file. |
| Browser preview | Register complete `FontFace` descriptors from the exact per-face URL and family. | CSS synthesis was the source of the wrong italic/weight appearance. |
| Selection UI | Advertise only real faces; load a real file on every face/weight/family selection. | A selectable label must correspond to a renderable asset. |
| Export snapshot | Prefer the matched catalog face and its exact URL before fallback URL derivation. | Export must receive the same bytes Preview selected. |
| Background preset | Emit `wordBoxes: {}` and `wordBackgrounds: {}` with canonical box fields disabled. | The shallow merge left a map the native renderer read. |
| Evidence | Add a native frame harness and inspect the resulting PNGs. | Unit assertions cannot prove the rendered face or the absence of a white box. |

## Pipeline verdict

**Sound and worth keeping**

- The typed OAMR/SceneIR evaluation and the `text_renderer` entry are shared by evaluation, native
  preview and export; a second renderer was not introduced.
- The Skia path followed by the capability-gated legacy fallback remains a valid design. For the
  supported static cases used here it produced clean, sharp glyph coverage.
- Skia antialiasing and fractional glyph positioning are deliberate, not the cause of the reported
  "poor text" effect. The principal visual defect was face selection plus stale serialized state.

**Duplicated and now constrained**

- Weight/style interpretation still exists in the editor, snapshot exporter and Rust font store.
  This slice gives the editor and exporter one exact face authority; Rust continues to infer
  descriptors from the supplied face names. That duplicate interpretation is contained but not
  eliminated. Removing family-level style claims entirely remains a worthwhile follow-up.
- The catalogue contains both family-level and per-face metadata. This fix does not delete the
  family-level layer because it still drives browsing and legacy families.

**Existing limitation that is not claimed as fixed**

- The native `FontStore` still has a deterministic fallback to another registered face (ultimately
  bundled Inter) if a requested face is absent. The supplied frames demonstrate this clearly: a
  missing Black Italic is not synthesized and is not equal to the exact asset. Registration now
  supplies the requested faces and the picker does not offer non-existent ones, which resolves the
  observed Poppins selection defect, but a failed network/catalog file can still lead to native
  substitution. A user-visible fallback diagnostic or explicit failure policy would be the next
  quality gate.
- Browser Preview and native Skia are different rasterizers, so pixel-for-pixel equality was not
  established. The corrected shared assets and property contract are verified at TS level; the
  attached PNGs are native-renderer output. A browser screenshot comparison at the final export
  resolution is still outstanding.
- The controlled outline/shadow frame and word-gap measurements pass, but optical balance for
  multi-line titles, line-height choice, very large-title performance and long-caption memory were
  not re-audited in this slice. The frames show no clipping or antialiasing problem for the tested
  faces; that is narrower than a full typographic quality signoff.
- Browser-preview components still read `wordBackgrounds` while the native evaluator also reads the
  legacy `wordBoxes` alias. The preset writer now clears both, so the reproduced defect is fixed and
  old state can no longer be revived by applying a preset. A project imported with only `wordBoxes`
  remains a possible preview/native disagreement until the carriers are migrated or both sides read
  both aliases. This is a known compatibility boundary, not claimed as resolved.

**Architecture decision**

No renderer replacement is justified by this evidence. The failure was not the rasterizer's
fundamental output on a correctly supplied face. Keep the existing pipeline, retain the exact
face-resolution contract, and add the two guardrails above (explicit native fallback reporting and
browser/native visual parity capture) before calling the whole Text & Subtitle subsystem qualified.
