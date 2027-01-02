/**
 * Font contract tests — F1 boundary cleanup.
 *
 * Verifies the one-way pipeline:
 *   catalog IFont[] -> toFontData() -> engine FontData[]
 *     -> groupFontFamilies() -> derived UI view-model
 *     -> ExportSnapshot.fonts (canonical triple, UI metadata stripped)
 */

import test, { describe, it } from "node:test";
import * as assert from "node:assert/strict";
import { toFontData, groupFontFamilies, normalizePersistedFonts } from "../src/features/editor/utils/fonts";
import type { IFont } from "../src/features/editor/interfaces/editor";
import { engineStore } from "../src/features/editor/engine/engine-core";
import { setFonts } from "../src/features/editor/engine/commands";
import { createExportSnapshot } from "../src/features/editor/render/export/snapshot";
import { withNativeTestStore } from "./native-store-probe-fixture";

// Legacy catalog rows carry DB residue (id/timestamps/userId) that the slim
// IFont view-model no longer declares — exactly what toFontData must consume.
type LegacyCatalogRow = IFont & {
  id: string;
  createdAt: string;
  updatedAt: string;
  userId: string | null;
};

const row = (overrides: Partial<LegacyCatalogRow> & { family: string; postScriptName: string }): LegacyCatalogRow => ({
  fullName: `${overrides.family} Regular`,
  url: `https://example.com/${overrides.postScriptName.toLowerCase()}.ttf`,
  preview: `https://example.com/${overrides.postScriptName.toLowerCase()}.png`,
  category: "sans-serif",
  id: `db-${overrides.postScriptName}`,
  createdAt: "2023-06-20T04:42:55.909Z",
  updatedAt: "2023-06-20T04:42:55.909Z",
  userId: null,
  ...overrides,
});

const CATALOG: LegacyCatalogRow[] = [
  row({ family: "Roboto", fullName: "Roboto Regular", postScriptName: "Roboto-Regular" }),
  row({ family: "Roboto", fullName: "Roboto Bold", postScriptName: "Roboto-Bold" }),
  row({ family: "Pacifico", postScriptName: "Pacifico-Regular", category: "handwriting" }),
  row({ family: "Aguafina Script", fullName: "Aguafina Script Regular", postScriptName: "AguafinaScript-Regular", category: "handwriting" }),
];

test("font catalog survives native commit and export projection", {
  skip: !process.env.OCTAVIUS_STORE_PROBE,
}, async () => {
  await withNativeTestStore(async (store) => {
    const fonts = toFontData(CATALOG);
    await store.dispatch(setFonts(fonts));
    const project = await store.project();
    assert.deepEqual(project.fonts, fonts);
    assert.ok(createExportSnapshot(project).fonts.some((font) => font.postScriptName === "Roboto-Regular"));
  });
});

describe("font contract", () => {
  describe("toFontData — catalog ingestion", () => {
    it("maps family -> name and keeps identity fields", () => {
      const [roboto] = toFontData([CATALOG[0]]);
      assert.deepEqual(roboto, {
        name: "Roboto",
        postScriptName: "Roboto-Regular",
        url: "https://example.com/roboto-regular.ttf",
        category: "sans-serif",
        preview: "https://example.com/roboto-regular.png",
      });
    });

    it("emits one FontData per catalog row (per style)", () => {
      const data = toFontData(CATALOG);
      assert.equal(data.length, 4);
      assert.ok(data.every((f) => typeof f.name === "string" && f.name.length > 0));
      assert.ok(data.every((f) => typeof f.postScriptName === "string" && f.postScriptName.length > 0));
    });
  });

  describe("groupFontFamilies — derived UI view-model", () => {
    it("groups styles under one family and picks Regular as default", () => {
      const compact = groupFontFamilies(toFontData(CATALOG));
      const roboto = compact.find((f) => f.family === "Roboto");
      assert.ok(roboto, "Roboto family missing");
      assert.equal(roboto.styles.length, 2);
      assert.equal(roboto.default.postScriptName, "Roboto-Regular");
      assert.deepEqual(
        roboto.styles.map((s) => s.postScriptName).sort(),
        ["Roboto-Bold", "Roboto-Regular"],
      );
    });

    it("falls back to the first style when no Regular variant exists", () => {
      const data = toFontData([
        { family: "Thin Face", fullName: "Thin Face Light", postScriptName: "ThinFace-Light", url: "u" },
      ]);
      const compact = groupFontFamilies(data);
      assert.equal(compact.length, 1);
      assert.equal(compact[0].default.postScriptName, "ThinFace-Light");
    });

    it("carries preview/url metadata for the pickers", () => {
      const compact = groupFontFamilies(toFontData(CATALOG));
      const roboto = compact.find((f) => f.family === "Roboto");
      assert.equal(roboto?.default.preview, "https://example.com/roboto-regular.png");
      assert.equal(roboto?.default.url, "https://example.com/roboto-regular.ttf");
    });
  });

  describe("engine FontData -> ExportSnapshot.fonts", () => {
    it("emits the canonical triple and strips UI metadata", () => {
      // Snapshot mapping is a pure projection. Committed font edits are
      // covered separately through the native command bridge.
      const project = { ...engineStore.getState(), fonts: toFontData(CATALOG) };
      const snap = createExportSnapshot(project);

      const robotoRegular = snap.fonts.find(
        (f) => f.name === "Roboto" && f.postScriptName === "Roboto-Regular"
      );
      assert.ok(robotoRegular, "Roboto-Regular not staged");
      assert.equal(robotoRegular.url, "https://example.com/roboto-regular.ttf");

      // PostScript-normalized alias registration (writer contract): the same
      // font is staged under BOTH the lowercase family key and the PS-derived
      // key when they differ ("Aguafina Script" -> "aguafina script" and
      // "aguafinascript"). The map values keep the family as `name`.
      const aguafina = snap.fonts.filter((f) => f.postScriptName === "AguafinaScript-Regular");
      assert.equal(aguafina.length, 2, "expected family-keyed + PostScript-keyed entries");
      assert.ok(aguafina.every((f) => f.name === "Aguafina Script"));

      assert.ok(
        snap.fonts.every((f) => !("preview" in f) && !("category" in f)),
        "UI metadata leaked into snapshot"
      );
    });
  });

  describe("persisted-project round-trip (legacy blob migration)", () => {
    // Simulates a pre-F1 localStorage blob: raw family-keyed catalog rows
    // inside `fonts`, plus the redundant compactFonts array.
    const LEGACY_BLOB_FONTS = CATALOG.map((f) => ({
      id: f.id,
      family: f.family,
      fullName: f.fullName,
      postScriptName: f.postScriptName,
      preview: f.preview,
      style: f.postScriptName,
      url: f.url,
      category: f.category,
      createdAt: f.createdAt,
      updatedAt: f.updatedAt,
      userId: null,
    }));

    it("migrates legacy rows to canonical FontData without losing identity", () => {
      const migrated = normalizePersistedFonts(LEGACY_BLOB_FONTS);
      assert.equal(migrated.length, LEGACY_BLOB_FONTS.length);
      for (const entry of migrated) {
        assert.equal(typeof entry.name, "string");
        assert.ok(entry.name.length > 0, "family lost during migration");
        assert.ok(entry.postScriptName.length > 0, "PostScript name lost during migration");
        assert.ok(entry.url, "url lost during migration");
        assert.ok(entry.preview, "picker metadata lost during migration");
      }
    });

    it("drops entries with no resolvable family instead of corrupting state", () => {
      const migrated = normalizePersistedFonts([
        { postScriptName: "Orphan-Regular" },
        { name: "Good Face", postScriptName: "GoodFace-Regular", url: "u" },
      ]);
      assert.equal(migrated.length, 1);
      assert.equal(migrated[0].name, "Good Face");
    });

    it("round-trips migrated fonts through project JSON", () => {
      // 1. load old blob -> migrated engine state
      const firstLoad = normalizePersistedFonts(LEGACY_BLOB_FONTS);
      const savedProject = { ...engineStore.getState(), fonts: firstLoad };

      // 2. persist (what saveProjectToStorage does)
      const blob = JSON.parse(JSON.stringify({ fonts: savedProject.fonts }));

      // 3. reload on next session — normalization must be idempotent
      const reloaded = normalizePersistedFonts(blob.fonts);
      assert.deepEqual(reloaded, firstLoad);

      // 4. font selection still resolves by PostScript name (the lookup the
      //    text/caption controls perform against details.fontFamily fallbacks)
      const fonts = reloaded;
      const selected = fonts.find((f) => f.postScriptName === "Roboto-Bold");
      assert.ok(selected, "caption/text selection lookup broken after reload");
      assert.equal(selected.name, "Roboto");

      // 5. picker metadata survives every hop
      const compact = groupFontFamilies(fonts);
      const roboto = compact.find((f) => f.family === "Roboto");
      assert.ok(roboto?.default.url && roboto?.default.preview);
    });
  });
});
