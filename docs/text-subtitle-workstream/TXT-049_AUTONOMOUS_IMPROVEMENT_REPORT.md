# TXT-049 — Text & Subtitle Autonomous Improvement Slice

Status: **partial subsystem improvement; not full subsystem qualification**

This report records the first evidence-led slice of the Text & Subtitle workstream. It does not claim
that the complete rendering, compositing, performance, and export program is finished.

## Governing constraints applied

- Diagnose from source and tests before changing behavior.
- Preserve the existing OAMR/SceneIR/native-store ownership model.
- Reuse the existing Radix `Select`, Studio color primitives, and native Skia/legacy text renderers.
- Do not add a second rendering pipeline, store, or capability path.
- Preserve serialized project fields, including legacy `boxBlur`.
- Preserve pre-existing working-tree changes; this slice adds no commit, branch operation, reset, or stash.

## Implementation plan

1. Audit the Text panel for duplicate controls and unsupported effect advertising.
2. Move Text selects and color controls onto shared Studio primitives.
3. Confirm whether `boxBlur` has a native caption-box backdrop path.
4. Remove browser-only effects that made Preview diverge from export.
5. Audit the production Skia word backend against the regression-tested legacy painter.
6. Add an explicit capability gate instead of silently dropping features in production.
7. Add regression tests for the UI contract, Preview parity, and native routing guard.
8. Record outstanding capability and runtime-qualification gaps without overstating completion.

## Confirmed findings and decisions

### 1. Native caption-box backdrop blur is not implemented

`boxBlur` is parsed into `WordBox.blur`, but the caption-box renderer does not sample or blur the
backdrop behind the box. The current native caption renderer paints the fill and border only. There is
no browser `backdropFilter` equivalent in the export path.

Decision for this slice:

- Keep accepting and preserving the serialized value for project compatibility.
- Remove browser `backdropFilter`/`WebkitBackdropFilter` from Preview styles so Preview no longer
  advertises a glass effect that export cannot produce.
- Label the UI mode honestly as **Glass tint** and show the native capability limitation instead of a
  slider with no export effect.

This is **not** a native backdrop-blur implementation. It is a parity correction plus an honest
capability contract. A true blurred backdrop remains an outstanding native-renderer task.

### 2. Production Skia path returned before features the legacy tests cover

The old `render_text` branch returned immediately after `render_words_skia`. The Skia word painter
does not reproduce all legacy-path behavior. Examples confirmed in source:

- per-word animated transforms and opacity;
- box shadows and legacy single-stroke/single-glow fields;
- per-word glow override (legacy performs an additional smaller glow pass);
- continuous style decoration across word runs;
- per-word backgrounds under overlapping words (Skia paints word-by-word instead of the legacy two-pass order);
- skew and glyph blur.

The unit-test build forces the legacy backend, so the regression suites were passing while these
production-only gaps remained.

Decision for this slice:

- Add `requires_legacy_painter` as the single capability gate in the Skia module.
- In production, use Skia only for the supported static subset and otherwise fall through to the existing
  authoritative legacy painter.
- Keep the gate list explicit and covered by tests so a future Skia feature port can remove entries
  deliberately.

This avoids creating another renderer. It uses the two already-owned paths, with the legacy path as
the correctness fallback.

### 3. Text panel controls were inconsistent and duplicated

The background, layout, and colors panels each had their own native `<select>` and color control code.
The replacement uses shared Studio components:

- `StudioSelect` over the existing Radix `Select`;
- shared `ColorChip` / `HexInput` over the existing color picker.

Existing effect order and property names were not changed.

## Owned-files record for this slice

Modified/created by this workstream:

- `apps/editor-ui/src/components/ui/studio-select.tsx` (new)
- `apps/editor-ui/src/components/ui/studio-color.tsx` (new)
- `apps/editor-ui/src/features/editor/panels/text-effect-capabilities.ts` (new)
- `apps/editor-ui/src/features/editor/panels/components/background-section/part_01.tsx`
- `apps/editor-ui/src/features/editor/panels/components/background-section/part_02.tsx`
- `apps/editor-ui/src/features/editor/panels/components/effects-section/part_01.tsx`
- `apps/editor-ui/src/features/editor/panels/components/effects-section/part_02.tsx`
- `apps/editor-ui/src/features/editor/panels/components/colors-section.tsx`
- `apps/editor-ui/src/features/editor/panels/components/layout-section.tsx`
- `apps/editor-ui/src/features/editor/panels/caption-preview.tsx`
- `apps/editor-ui/src/features/editor/player/styles/part_01.ts`
- `apps/editor-ui/src/features/editor/render/shared/caption-box-style.ts`
- `apps/editor-ui/tests/text-subsystem-ui-contract.test.ts` (new)
- `apps/editor-ui/tests/preview-style-parity.test.ts`
- `rust/export/crates/evaluation/src/text_renderer/skia_paint.rs`
- `rust/export/crates/evaluation/src/text_renderer/pipeline.rs`
- `docs/text-subtitle-workstream/TXT-049_AUTONOMOUS_IMPROVEMENT_REPORT.md` (this report)

Not owned or changed by this slice: `text-section.tsx`, `utils/text-composition.ts`, and the other
pre-existing native-authority, audio, timeline, and session files already present in the working tree.

## Change ledger

| Area | Change | Why |
| --- | --- | --- |
| Text selects | Background fill/gradient, text mode/break, and color gradient select controls use `StudioSelect` with accessible labels. | Remove five native-select implementations and make interaction consistent. |
| Color controls | Shared `ColorChip` and `HexInput` replace three local color-control implementations. | One accessible color contract for Background, Text, and Effects. |
| Glass mode | `TEXT_BOX_FILL_MODES` and capability note are shared; unsupported blur sliders were removed and the label is "Glass tint". | Do not imply native backdrop blur. |
| Preview parity | `backdropFilter` and `WebkitBackdropFilter` generation removed from shared box styles and caption preview. | Preview previously showed an effect absent from native export. |
| Skia capability gate | `requires_legacy_painter` added and called before the Skia early return. | Production no longer silently loses animated/effect/decorated/backplate text behavior. |
| Native tests | Guard tests cover static/reveal-only frames and animated, shadow, glow, stroke, decoration, skew, blur, and backplate cases. | Keep production capability routing explicit and regression-tested. |
| Preview tests | Added an assertion that box styles never emit browser-only backdrop blur. | Prevent reintroduction of a Preview-only glass effect. |

## Integration dependency ledger

| Dependency | Contract used here | Status / owner boundary |
| --- | --- | --- |
| OAMR / SceneIR typography emission | Supplies `EvaluatedTypography`, `WordLayout`, and optional `TypographyDynamicState`. | Existing authority; not modified. The capability gate trusts these fields and does not re-evaluate animation. |
| Native font store | Resolves family/weight/style and supplies font bytes for both Skia and legacy glyph painting. | Existing ownership; unchanged by this slice. |
| Native box/background painter | Paints the group box before word rendering and owns all native box geometry. | Existing authority. Backdrop sampling would belong here if the product adds real backdrop blur. |
| GPU Text executor | Produces the text layer consumed by the renderer pipeline. | Existing CPU raster + texture upload path remains; no replacement texture pipeline was introduced. |
| Editor UI -> project model | Background, Text, and Effects panels write the existing box/effect fields. | No property rename or reorder. Legacy `boxBlur` serialization remains intact. |
| Preview style bridge | `caption-box-style.ts` and player styles generate DOM/CSS preview. | Now intentionally excludes browser-only backdrop blur. |

## Verification evidence

Commands run from `apps/editor-ui`:

```text
npm exec tsc -- --noEmit --incremental false
```

Result: passed (no TypeScript diagnostics).

```text
node --import tsx --test tests/text-subsystem-ui-contract.test.ts tests/preview-style-parity.test.ts tests/text-composition.test.ts
```

Result: **12 passed, 0 failed**.

Commands run from `rust/export` using the repository's existing prebuilt Skia target:

```text
cargo test -p ner-evaluation --lib text_renderer:: --offline
```

Result: **86 passed, 0 failed**.

The native test build compiled the modified `ner-evaluation` crate with the `skia-paint` feature. The
existing tests still exercise the legacy painter by default; Skia-specific rendering tests call the
Skia painter directly, and the new capability gate tests cover the routing decision.

A first standalone native build attempt failed because `skia-bindings` tried to download/build Skia and
could not locate LLVM. That attempt's temporary 1,061.7 MB `.cargo-target` directory was removed after
verification. The successful test run used the pre-existing target and did not modify the working tree's
tracked dependencies.

## Outstanding integration and qualification work

1. **Real native backdrop blur**: implement or decline it as a product capability. Today the only
   supported glass behavior is a translucent tint. Legacy `boxBlur` data is retained but not rendered.
2. **Visual / export qualification**: no screenshot, GPU readback, or rendered export comparison was
   performed in this slice. The TS and native tests are unit/contract tests, not visual acceptance.
3. **Preview/export runtime parity**: continue end-to-end parity checks, including compositing order,
   animated group boxes, GPU text uploads, and alpha premultiplication.
4. **Performance**: the GPU Text node still CPU-rasterizes glyph masks and uploads a texture. No
   benchmark or long-duration playback qualification was run.
5. **Owning integration boundary**: OAMR/SceneIR integration and the other in-flight native-authority
   changes must converge before release qualification.
6. **Visual acceptance criteria**: define explicit text clipping, reveal, outline, stroke, shadow, and
   box-radius tolerance thresholds before declaring production parity.

## Completion gate

This slice is complete for the listed UI consistency, honest glass capability, and production Skia
safety fixes. The Text & Subtitle subsystem is **not** declared fully qualified; the outstanding items
above remain required for a professional-quality release claim.
