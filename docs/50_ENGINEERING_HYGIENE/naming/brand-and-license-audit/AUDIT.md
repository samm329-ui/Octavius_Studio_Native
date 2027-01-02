# Octavius branding and open-source readiness audit

## Scope

This is an engineering inventory of the working tree, including tracked and non-ignored untracked files. It does not establish trademark clearance, copyright ownership or release compliance. No registry keys or source notices were changed.

- [Reference index](evidence/OCTAVIUS_BRAND_REFERENCE_INDEX.csv) records 16,113 lexical matches in 1,649 files. Line 0 means a filename match. The index includes historical documents, tests, generated files and ordinary-word false positives.
- [Dependency license inventory](licenses/OCTAVIUS_DEPENDENCY_LICENSE_INVENTORY.csv) contains 2,691 package records from three Cargo metadata resolutions, the installed editor pnpm license listing and two npm lockfiles. Packages can appear in multiple workspaces.
- The initial scan checked 8,007 paths. It skipped binary contents, 48 files above 8 MB and 3 unreadable or non-UTF-8 files. The supplemental registry scan covered application, engine, export and tooling source. Ignored files, Git history and visual similarity were not comprehensively audited.

## Highest-priority branding findings

| Area | Evidence | Recommended action |
|---|---|---|
| Adobe Lumetri | `rust/engine/crates/octavius-core/src/lumetri.rs`, `lumetri_registry.rs`, `apps/editor-ui/src/features/editor/engine/lumetri-types/`, `rust/export/crates/renderer/src/lumetri.rs` | The canonical kind is already `ocx-color-grade`; `cc-lumetri` remains a legacy identifier. Use Octavius Color Grading for public labels and new documentation. Review generated schema names and internal symbols separately. Preserve old project decoding and test round trips. |
| Film Impact | `rust/engine/crates/octavius-core/src/effects_registry/film_impact.rs`, `apps/editor-ui/src/features/editor/data/video-effects/categories/ocx-looks.ts` | Registry descriptions still name Film Impact. Replace public descriptions with accurate effect descriptions. Existing `ocx-fx-*` kinds and labels already provide a starting point. Inventory disabled `fi-*` entries before changing IDs. |
| Premiere comparison | `rust/engine/crates/octavius-core/src/transitions_registry.rs:28` | Remove the “Premiere Pro-accurate” claim from Additive Dissolve. Describe the actual compositing behavior and verify it. Search UI help and comments for similar claims. |
| Keying and audio labels | `apps/editor-ui/src/features/editor/data/video-effects/categories/keying.ts`, `apps/editor-ui/src/features/editor/data/audio-effects/categories/creative.ts` | Display labels already include Chroma Key, Simple Color Key and Guitar Processing. Legacy kinds include `ultra-key`, `color-key` and `guitar-suite`. Treat these as compatibility-sensitive; evaluate brand risk before migrating. |
| Menu and workflow comparisons | `apps/editor-ui/src/features/editor/menu-adoption/catalog.ts`, `timeline/clip-context-adoption.ts`, `menu-bar.tsx`, `ai/tools/help-tools.ts` | Review copied menu ordering, wording and help claims. Replace “FilmCraft” and “DaVinci-style” comparisons in product-facing content with descriptions of Octavius behavior. Inspect visual layout and assets separately. |
| External interchange | `apps/editor-ui/src/features/editor/connector-export-modal.tsx`, `interchange/adapter.ts`, `connector/src/writers/xmeml-writer.ts` | Premiere Pro and DaVinci Resolve identify actual export destinations. Retain accurate compatibility references and avoid implying endorsement. Keep wire values `premiere` and `resolve` stable unless a migration is planned. |

The reference index also includes Final Cut/FCP, Avid, After Effects, Photoshop, Fairlight, Fusion, CapCut and other terms. Many matches concern formats, external products, comments or ordinary words. Review each occurrence in context. Camera log names, codec names and standard interchange formats can be necessary for compatibility. A shared generic term such as blur, dissolve, keyframe, color wheels or timeline does not by itself establish infringement.

## Provenance and licensing

- FilmCraft is also a code provenance issue. [Renderer vendor provenance](../../../../rust/export/crates/renderer/src/vendor/VENDOR.md) records copied algorithms. [Transition fixture attribution](../../../../rust/export/tests/fixtures/original-transition-ids.txt.attribution) identifies MIT OR Apache-2.0. Preserve upstream notices and verify each copied file against the actual upstream license and revision.
- [Transit notices](../../../../rust/engine/vendor/transit/TRANSIT-NOTICE.md), [attribution](../../../../rust/engine/vendor/transit/TRANSIT-ATTRIBUTION.md) and [audio third-party inventory](../../../20_SUBSYSTEM_SPECS/audio/THIRD-PARTY-NOTICES.md) document vendored components and additional licenses. Preserve copyright notices, license text and applicable NOTICE material. The link to the audio inventory is also available at `docs/20_SUBSYSTEM_SPECS/audio/THIRD-PARTY-NOTICES.md`.
- The bundled [FFmpeg notice](../../../../apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/LICENSE.txt) describes a static GPLv3 build with `--enable-gpl --enable-version3`. Review the actual shipped binaries, source availability, build configuration and distribution obligations before release. A second copy is under the export decoder. Codec patent questions need separate review.
- Cargo workspace metadata declares MIT in `rust/engine/Cargo.toml`. The inventory contains two undeclared records for the same local `octavius-audio-lab-core` package. Review its manifest. Package metadata alone does not grant rights to all repository contents. Confirm the intended root license, copyright holder and contributor permissions.
- The desktop pnpm license command failed because a package index was missing. The editor pnpm listing covers installed packages; lockfiles may include additional platforms and optional packages. Complete desktop and release-target inventories in a clean dependency environment. Review fonts, images, media fixtures, model weights, external services and installer contents independently.
- The existing `third-party-attribution-preservation.test.ts` checks selected notice hashes. Do not rewrite its baseline to conceal attribution changes.

## Proposed migration

1. Create an Octavius-owned display catalog with stable IDs and accurate, descriptive labels. Update UI, tool descriptions, presets and registry descriptions together.
2. Keep external import/export identifiers and third-party notices where required. Separate compatibility aliases from new canonical IDs.
3. For any changed persisted identifier, add versioned migration, old-project and preset fixtures, native and frontend parity tests, and export round-trip checks. Do not perform global search-and-replace.
4. Review proprietary assets, code provenance, look-and-feel and any claims of equivalence. Seek qualified trademark and open-source counsel for the markets and distribution model involved.
5. Assemble a release-specific notice bundle and software bill of materials, review license expressions and source obligations, and verify the installer against that bundle.

## Existing work and limits

[Stage A naming report](../OCTAVIUS_NAMING_STAGE_A_IMPLEMENTATION_REPORT.md) records earlier display-label changes and deliberately preserved IDs. [Revision 03](../OCTAVIUS_NAMING_STRATEGY_REVISION_03.md) documents deferred effect naming. These historical reports do not prove current release clearance.

## Reference guidance

- [USPTO likelihood of confusion](https://www.uspto.gov/trademarks/search/likelihood-confusion)
- [U.S. Copyright Office overview](https://www.copyright.gov/what-is-copyright/)
- [FFmpeg licensing guidance](https://www.ffmpeg.org/legal.html)
- [MIT license](https://opensource.org/license/mit)
- [Apache License 2.0](https://apache.org/licenses/LICENSE-2.0.html)
