import type { FontCatalogItem } from "../data/fonts/types";
import { FONTS } from "../data/fonts";

/**
 * One authoritative mapping from a requested text style
 * (family + numeric weight + italic) to a concrete font file.
 *
 * The editor used to have two incompatible notions of a "face": the picker
 * described faces with `FONT_DEFINITIONS`, while the asset registry stored
 * files in `FONTS`. The browser then loaded only the family's base file and
 * CSS synthesized the remaining weights/italics. Native export could load a
 * different file. Both outcomes are wrong: the user asked for a specific
 * face, and every renderer must use the file that actually contains it.
 */

export interface FontFaceSpec {
  weight: number;
  italic: boolean;
}

const WEIGHT_LABELS: Array<[RegExp, number]> = [
  [/thin|hairline/, 100],
  [/extralight|ultralight/, 200],
  [/light/, 300],
  [/regular|normal|book/, 400],
  [/medium/, 500],
  [/semibold|demibold/, 600],
  [/extrabold|ultrabold/, 800],
  [/black|heavy/, 900],
  [/bold/, 700],
];

const WEIGHT_NAMES: Record<number, string> = {
  100: "Thin",
  200: "ExtraLight",
  300: "Light",
  400: "Regular",
  500: "Medium",
  600: "SemiBold",
  700: "Bold",
  800: "ExtraBold",
  900: "Black",
};

const NAMED_WEIGHTS: Record<string, number> = {
  thin: 100,
  extralight: 200,
  light: 300,
  normal: 400,
  regular: 400,
  medium: 500,
  semibold: 600,
  bold: 700,
  extrabold: 800,
  black: 900,
};

export function normalizeFontFamily(name: string): string {
  let result = (name ?? "").trim().toLowerCase();
  // Strip repeated style tokens so a PostScript-style key such as
  // "Poppins-ExtraBoldItalic" resolves to the same family as "Poppins".
  let previous = "";
  while (result !== previous) {
    previous = result;
    result = result
      .replace(/[-_ ]?(regular|bold|light|medium|semibold|extrabold|black|thin|italic|oblique)$/i, "")
      .trim();
  }
  return result.replace(/[-_]+/g, " ").replace(/\s+/g, " ").trim();
}

export function parseFontWeight(value: unknown): number {
  if (typeof value === "number" && Number.isFinite(value)) {
    return clampWeight(Math.round(value));
  }
  const text = String(value ?? "").trim().toLowerCase();
  if (!text) return 400;
  if (/^\d+(\.\d+)?$/.test(text)) return clampWeight(Math.round(Number(text)));
  const compact = text.replace(/[\s_-]/g, "");
  return NAMED_WEIGHTS[compact] ?? 400;
}

export function isItalicStyle(style: unknown): boolean {
  const text = String(style ?? "").trim().toLowerCase();
  return text === "italic" || text === "oblique";
}

function clampWeight(weight: number): number {
  return Math.min(900, Math.max(100, weight));
}

/** Infer the real weight/style from the PostScript name of a face. */
export function faceSpecFromPostScriptName(postScriptName: string): FontFaceSpec {
  const suffix = (postScriptName.split("-").pop() ?? postScriptName).toLowerCase().replace(/[\s_-]/g, "");
  const italic = suffix.includes("italic") || suffix.includes("oblique");
  for (const [pattern, weight] of WEIGHT_LABELS) {
    if (pattern.test(suffix)) return { weight, italic };
  }
  return { weight: 400, italic };
}

export function faceSpecOf(weight: unknown, style: unknown): FontFaceSpec {
  return { weight: parseFontWeight(weight), italic: isItalicStyle(style) };
}

/** The exact PostScript face name Google Fonts uses for a selector. */
export function postScriptNameForFace(
  family: string,
  weight: number | string,
  italic = false,
): string {
  const familyName = family.trim().replace(/\s+/g, "");
  const numericWeight = parseFontWeight(weight);
  if (italic && numericWeight === 400) return `${familyName}-Italic`;
  const suffix = WEIGHT_NAMES[numericWeight] ?? "Regular";
  return `${familyName}-${suffix}${italic ? "Italic" : ""}`;
}

/**
 * Find a real catalog face. No nearest-weight fallback is returned: callers
 * that need a fallback must ask for it explicitly, so a missing Black Italic
 * file is never silently reported as a successful Black Italic selection.
 */
export function findCatalogFace(
  family: string,
  weight: unknown,
  style: unknown,
  catalog: FontCatalogItem[] = FONTS,
): FontCatalogItem | undefined {
  const wanted = faceSpecOf(weight, style);
  const wantedFamily = normalizeFontFamily(family);
  return catalog.find((face) => {
    if (normalizeFontFamily(face.family) !== wantedFamily) return false;
    const actual = faceSpecFromPostScriptName(face.postScriptName);
    return actual.weight === wanted.weight && actual.italic === wanted.italic;
  });
}

/** Build the list of faces a family can actually render, without duplicates. */
export function availableFacesForFamily(
  family: string,
  catalog: FontCatalogItem[] = FONTS,
): FontFaceSpec[] {
  const wantedFamily = normalizeFontFamily(family);
  const seen = new Set<string>();
  const faces: FontFaceSpec[] = [];
  for (const face of catalog) {
    if (normalizeFontFamily(face.family) !== wantedFamily) continue;
    const spec = faceSpecFromPostScriptName(face.postScriptName);
    const key = `${spec.weight}|${spec.italic}`;
    if (seen.has(key)) continue;
    seen.add(key);
    faces.push(spec);
  }
  return faces;
}

export function cssFontWeight(weight: unknown): string {
  return String(parseFontWeight(weight));
}

export function faceLabel(weight: unknown, italic: boolean): string {
  const numeric = parseFontWeight(weight);
  const weightName = WEIGHT_NAMES[numeric] ?? String(numeric);
  return `${weightName}${italic ? " Italic" : ""}`;
}
