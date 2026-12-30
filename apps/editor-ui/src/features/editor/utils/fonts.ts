import type { FontData } from "../engine/engine-core";
import { ICompactFont, IFont } from "../interfaces/editor";
import { groupBy } from "lodash";
import { FONTS } from "../data/fonts";
import type { FontCatalogItem } from "../data/fonts/types";
import { findCatalogFace, faceSpecFromPostScriptName, isItalicStyle } from "./font-faces";

export const loadFonts = async (
  fonts: { family: string; url?: string; weight?: string; style?: string }[]
) => {
  for (const font of fonts) {
    if (!font.url) continue;
    try {
      // Remove any existing font with same family + weight + style to avoid
      // duplicates, then re-register from the URL.
      const existing = Array.from(document.fonts).find(
        (f) =>
          f.family === font.family &&
          (!font.weight || f.weight === font.weight) &&
          (!font.style || f.style === font.style)
      );
      if (existing) {
        document.fonts.delete(existing);
      }
      const descriptors: FontFaceDescriptors = {};
      if (font.weight) descriptors.weight = font.weight;
      if (font.style) descriptors.style = font.style;
      const loaded = await new FontFace(
        font.family,
        `url(${font.url})`,
        descriptors
      ).load();
      document.fonts.add(loaded);
    } catch (e) {
      console.warn(
        `[fonts] Failed to load "${font.family}" (weight:${font.weight || "400"}) from ${font.url}:`,
        e
      );
    }
  }
};

// Successful face loads are remembered per document. The old callers invoked
// `loadFonts` with the family base URL on every render, deleting/re-inserting
// the same font and never registering the requested weight/italic face.
const catalogFaceLoads = new Map<string, Promise<boolean>>();

/**
 * Register the concrete catalog file for a requested face. Returns false when
 * that exact face does not exist; callers must not invent one or silently
 * substitute Regular and then call it a match.
 */
export function ensureCatalogFace(
  family: string,
  weight: unknown,
  style: unknown,
  catalog: FontCatalogItem[] = FONTS,
): Promise<boolean> {
  const face = findCatalogFace(family, weight, style, catalog);
  if (!face?.url) return Promise.resolve(false);
  const spec = faceSpecFromPostScriptName(face.postScriptName);
  const key = `${family.trim().toLowerCase()}|${spec.weight}|${spec.italic}`;
  const cached = catalogFaceLoads.get(key);
  if (cached) return cached;
  const weightText = String(spec.weight);
  const styleText = spec.italic ? "italic" : "normal";
  const existing = Array.from(document.fonts).find(
    (item) =>
      item.family === family &&
      item.weight === weightText &&
      item.style === styleText,
  );
  if (existing) document.fonts.delete(existing);
  const load = new FontFace(
    family,
    `url(${face.url})`,
    { weight: weightText, style: styleText },
  )
    .load()
    .then((loaded) => {
      document.fonts.add(loaded);
      return true;
    })
    .catch((error) => {
      console.warn(
        `[fonts] Failed to load exact face "${family}" ${weightText} ${styleText} from ${face.url}:`,
        error,
      );
      // A transient network failure must not poison the selection forever.
      catalogFaceLoads.delete(key);
      return false;
    });
  catalogFaceLoads.set(key, load);
  return load;
}

/** Ensure every real face referenced by a caption/text clip is in the browser. */
export async function ensureTextFaces(details: Record<string, any>): Promise<void> {
  const family = typeof details.fontFamily === "string" ? details.fontFamily : "";
  if (!family) return;
  const weight = details.fontWeight;
  const style = details.fontStyle;
  const jobs: Promise<boolean>[] = [ensureCatalogFace(family, weight, style)];

  const perWordFamilies = (details.wordFontFamilies ?? {}) as Record<string, unknown>;
  const perWordWeights = (details.wordWeights ?? {}) as Record<string, unknown>;
  const perWordStyles = (details.wordFontStyles ?? {}) as Record<string, unknown>;
  for (const [index, perWordFamily] of Object.entries(perWordFamilies)) {
    if (typeof perWordFamily !== "string" || !perWordFamily.trim()) continue;
    jobs.push(
      ensureCatalogFace(
        perWordFamily,
        perWordWeights[index] ?? weight,
        perWordStyles[index] ?? style,
      ),
    );
  }
  // An italic override without a family override still needs the family's
  // italic file. Regular overrides are covered by the base request.
  for (const [index, perWordStyle] of Object.entries(perWordStyles)) {
    if (!isItalicStyle(perWordStyle) || index in perWordFamilies) continue;
    jobs.push(ensureCatalogFace(family, perWordWeights[index] ?? weight, perWordStyle));
  }
  await Promise.all(jobs);
}

// ─── Canonical ingestion ───────────────────────────────────────────────────
// The font catalog arrives as legacy UI/DB rows. Convert ONCE, here, into the
// engine-canonical FontData. Everything downstream (engine state, snapshot
// writer, UI grouping) consumes only FontData.

export const toFontData = (catalog: IFont[]): FontData[] =>
  catalog.map((f) => ({
    name: f.family,
    postScriptName: f.postScriptName,
    url: f.url,
    category: f.category,
    preview: f.preview,
  }));

/**
 * Normalize font entries loaded from a persisted project blob.
 *
 * Old blobs store raw catalog rows (family-keyed, DB residue) and a redundant
 * compactFonts array. This collapses whatever is in `fonts` into canonical
 * FontData, dropping entries without a resolvable family or PostScript name,
 * so save -> reload round-trips without losing font identity.
 */
export const normalizePersistedFonts = (
  raw: Array<Partial<FontData> & { family?: string }> | undefined
): FontData[] =>
  (raw ?? [])
    .map((f) => ({
      name: f.name ?? f.family ?? "",
      postScriptName: f.postScriptName ?? "",
      url: f.url,
      category: f.category,
      preview: f.preview,
    }))
    .filter((f) => f.name && f.postScriptName);

const styleLabelOf = (postScriptName: string): string => {
  const end = postScriptName.lastIndexOf("-");
  if (end === -1) return "Regular";
  return postScriptName.substring(end + 1).replace("Italic", " Italic");
};

const toStyleRow = (f: FontData): IFont => ({
  family: f.name,
  fullName: styleLabelOf(f.postScriptName),
  postScriptName: f.postScriptName,
  url: f.url,
  preview: f.preview,
  category: f.category,
});

/**
 * Derive the UI family grouping from canonical engine state.
 * Pure view-model computation — the result is never dispatched or persisted.
 */
export const groupFontFamilies = (fonts: FontData[]): ICompactFont[] => {
  const fontsGroupedByFamily = groupBy(fonts, (font) => font.name);

  return Object.keys(fontsGroupedByFamily).map((family) => {
    const fontsInFamily = fontsGroupedByFamily[family];
    const regularFont = fontsInFamily.find((font) =>
      /regular/i.test(font.postScriptName)
    );
    const defaultEntry = regularFont ?? fontsInFamily[0];
    return {
      family,
      styles: fontsInFamily.map(toStyleRow),
      default: toStyleRow(defaultEntry),
    };
  });
};
