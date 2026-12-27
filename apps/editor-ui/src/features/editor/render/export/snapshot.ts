/**
 * render/export/snapshot.ts — Frozen export snapshot
 *
 * Reads the full engine state and produces an ExportSnapshot.
 * The snapshot is the only source of truth during export.
 * Once created:
 *   - Edits made afterward do not affect the export
 *   - Cancelling export does not change the project
 *   - Reopening the project does not change the export already in progress
 *   - The export is fully deterministic — same snapshot always produces the same video
 */

import { engineStore, type Project, type Clip, type Track, type Transition, type KeyframeTrack } from "../../engine/engine-core";
import type { ExportSnapshot, ExportTrack, ExportClip, ExportTransition, ExportKeyframeTrack } from "./types";
import { SNAPSHOT_VERSION, EVALUATOR_VERSION } from "./types";
import { recordSnapshot } from "../shared/export-tracer";
import { canonicalizeClipKeyframes, canonicalizeCropDetails } from "./snapshot-canonicalize";
import { canonicalizeClipMasks, canonicalizeEffectMasks } from "./mask-canonicalize";
import { FONT_DEFINITIONS } from "../../data/font-definitions";
import { FONTS } from "../../data/fonts";
import {
	findCatalogFace,
	normalizeFontFamily,
} from "../../utils/font-faces";
import { getFamily } from "../../transitions/family-map";
import { resolveUniformBag } from "../../transitions/params";
import { getTransitionDef } from "../../data/video-transitions";
import { TRANSITION_DEFAULT_UNIFORMS } from "../../transitions/uniform-defaults";
import { rationalFromFpsInput, DEFAULT_SEQUENCE_SETTINGS } from "../../settings/sequence-settings-model";
import { validCanvasPair } from "../../settings/load-sequence-repair";

const normalizeFamily = normalizeFontFamily;

function gcd(a: number, b: number): number {
  let x = Math.abs(a);
  let y = Math.abs(b);
  while (y !== 0) {
    const t = y;
    y = x % y;
    x = t;
  }
  return x || 1;
}

/**
 * Exact rational frame rate of a sequence (EA-02): the persisted timebase
 * when present, else the float fps as a gcd-reduced millihertz rational.
 * The float `fps` stays as the legacy/display mirror only.
 */
function sequenceFrameRate(seq: {
  fps?: number;
  timebase?: { num: number; den: number };
}): { fps: number; fpsNum: number; fpsDen: number } {
  const tb = seq.timebase;
  if (
    tb &&
    Number.isInteger(tb.num) &&
    Number.isInteger(tb.den) &&
    tb.num > 0 &&
    tb.den > 0
  ) {
    const g = gcd(tb.num, tb.den);
    const fpsNum = tb.num / g;
    const fpsDen = tb.den / g;
    return { fps: fpsNum / fpsDen, fpsNum, fpsDen };
  }
  const fpsFloat = seq.fps ?? 30;
  if (!Number.isFinite(fpsFloat) || fpsFloat <= 0) {
    return { fps: 30, fpsNum: 30, fpsDen: 1 };
  }
  // Phase 4 D7: snap standard broadcast rates to their exact rationals
  // (23.976 -> 24000/1001) instead of millihertz (2997/125), matching the
  // Rust protocol derivation on every export route.
  const derived = rationalFromFpsInput(String(fpsFloat));
  if (derived) {
    return { fps: derived.num / derived.den, fpsNum: derived.num, fpsDen: derived.den };
  }
  const scaled = Math.round(fpsFloat * 1000);
  const g = gcd(scaled, 1000);
  return { fps: fpsFloat, fpsNum: scaled / g, fpsDen: 1000 / g };
}

export function createExportSnapshot(projectOverride?: Project): ExportSnapshot {
  const project: Project = projectOverride ?? engineStore.getState();
  const rootSeq = project.sequences[project.rootSequenceId];
  if (!rootSeq) throw new Error("No root sequence found");

  const { fps, fpsNum, fpsDen } = sequenceFrameRate(rootSeq);
  // Batch 4 (D6): validate the canvas pair — a malformed pair (0×0, partial,
  // over-bound) exports at the canonical portrait fallback, never at 0-huge
  // dims. Loaded projects are already normalized; this is defense for
  // snapshot builds from unnormalized in-memory states.
  const { width, height } = validCanvasPair(rootSeq.canvas) ?? {
    width: DEFAULT_SEQUENCE_SETTINGS.width,
    height: DEFAULT_SEQUENCE_SETTINGS.height,
  };

  // Compute frame range from mark in/out — use natural end (from clips) like the player does
  const markIn = project.ui?.markIn ?? null;
  const markOut = project.ui?.markOut ?? null;

  // Natural end from clips (matches how player.tsx computes duration)
  const allClips = Object.values(project.clips);
  const naturalEndMs = allClips.length > 0
    ? Math.max(...allClips.map(c => c?.display?.to ?? 0))
    : 0;

  const startMs = markIn ?? 0;
  const endMs = markOut ?? (naturalEndMs > 0 ? naturalEndMs : rootSeq.duration);
  // EA-02: frame indices from the exact rational rate (single division by
  // fpsDen), never from a rounded integer fps.
  const startFrame = Math.floor((startMs * fpsNum) / (1000 * fpsDen));
  const endFrame = Math.ceil((endMs * fpsNum) / (1000 * fpsDen));
  const totalFrames = Math.max(0, endFrame - startFrame);

  // Copy tracks (filter hidden)
  const tracks: ExportTrack[] = Object.values(project.tracks)
    .filter((t) => !t.hidden)
    .map((t) => ({
      id: t.id,
      type: t.type,
      group: t.group,
      name: t.name,
      order: t.order,
      locked: t.locked,
      muted: t.muted,
      hidden: t.hidden,
      clipIds: [...t.clipIds],
      solo: (t as { solo?: boolean }).solo ?? false,
      effects: ((t as { appliedEffects?: ExportTrack["effects"] }).appliedEffects ?? []) as ExportTrack["effects"],
      format: (t as { format?: ExportTrack["format"] }).format,
    }));

  // Copy clips (full details preserved)
  // Projects hydrated from disk (or authored by tooling) may omit the
  // `keyframeIds` projection entirely. Spreading it threw a TypeError and
  // aborted export before the native runtime was reached. A missing field is
  // a legacy-compatible empty list; a present but malformed value is a real
  // data-integrity defect and fails closed with a named clip.
  const safeKeyframeIds = (value: unknown, clipId: string): string[] => {
    if (value === undefined || value === null) return [];
    if (!Array.isArray(value)) {
      throw new Error(`Export snapshot: clip ${clipId} has non-array keyframeIds`);
    }
    return value.map((id, index) => {
      if (typeof id !== "string") {
        throw new Error(`Export snapshot: clip ${clipId} keyframeIds[${index}] is not a string`);
      }
      return id;
    });
  };

  const safeTrim = (clip: {
    trim: { from: number; to: number };
    sourceDuration?: number;
  }): { from: number; to: number } => {
    const hardEnd = (clip.sourceDuration ?? (clip.trim.to - clip.trim.from) / 1000) * 1000;
    let from = Math.min(Math.max(clip.trim.from, 0), hardEnd);
    let to = Math.min(Math.max(clip.trim.to, from + 100), hardEnd);
    if (!(to > from)) {
      // Defensive: never export an invalid clip state. Log and fix to a sane window.
      console.error("[Snapshot] Invalid clip state detected", {
        id: (clip as { id?: string }).id,
        trim: clip.trim,
        sourceDuration: clip.sourceDuration,
      });
      to = Math.max(from + 100, hardEnd);
    }
    return { from, to };
  };

  // Copy clips (full details preserved)
  const clips: ExportClip[] = Object.values(project.clips).map((c) => ({
    id: c.id,
    type: c.type,
    trackId: c.trackId,
    name: c.name,
    display: { from: c.display.from, to: c.display.to },
    trim: safeTrim(c),
    transform: { ...c.transform },
    details: canonicalizeClipMasks(canonicalizeCropDetails(deepCopyDetails(c.details), width, height), width, height),
    appliedEffects: c.appliedEffects.map((e) => ({
      id: e.id,
      kind: e.kind,
      params: canonicalizeEffectMasks({ ...e.params }, width, height),
      enabled: e.enabled,
    })),
    keyframeIds: safeKeyframeIds(c.keyframeIds, c.id),
    sourceFps: c.sourceFps,
    sourceDuration: c.sourceDuration,
    isMerged: c.isMerged,
    mergedClipData: c.mergedClipData?.map((child) => ({
      id: child.id,
      type: child.type,
      trackId: child.trackId,
      name: child.name,
       display: { from: child.display.from, to: child.display.to },
       trim: safeTrim(child),
      transform: { ...child.transform },
      details: canonicalizeClipMasks(canonicalizeCropDetails(deepCopyDetails(child.details), width, height), width, height),
      appliedEffects: child.appliedEffects.map((e) => ({
        id: e.id,
        kind: e.kind,
        params: canonicalizeEffectMasks({ ...e.params }, width, height),
        enabled: e.enabled,
      })),
      keyframeIds: safeKeyframeIds(child.keyframeIds, child.id),
      sourceFps: child.sourceFps,
      sourceDuration: child.sourceDuration,
      isMerged: child.isMerged,
      mergedClipData: child.mergedClipData?.map((grandchild) => ({
        id: grandchild.id,
        type: grandchild.type,
        trackId: grandchild.trackId,
        name: grandchild.name,
        display: { from: grandchild.display.from, to: grandchild.display.to },
        trim: safeTrim(grandchild),
        transform: { ...grandchild.transform },
        details: canonicalizeClipMasks(canonicalizeCropDetails(deepCopyDetails(grandchild.details), width, height), width, height),
        appliedEffects: grandchild.appliedEffects.map((e) => ({
          id: e.id,
          kind: e.kind,
          params: canonicalizeEffectMasks({ ...e.params }, width, height),
          enabled: e.enabled,
        })),
        keyframeIds: safeKeyframeIds(grandchild.keyframeIds, grandchild.id),
        sourceFps: grandchild.sourceFps,
        sourceDuration: grandchild.sourceDuration,
      })),
    })),
  }));

  // Copy transitions (filter out orphaned ones that reference deleted clips)
  const clipIdSet = new Set(clips.map((c) => c.id));
  const transitions: ExportTransition[] = Object.values(project.transitions)
    .filter((t) => t && clipIdSet.has(t.outgoingClipId))
    .map((t) => ({
      id: t.id,
      kind: t.kind,
      // Single source of truth: family + shader + resolved controls are
      // computed here so Rust receives fully-resolved values and never has to
      // guess defaults or re-derive the family.
      family: getFamily(t.kind) ?? "",
      shader: t.kind,
      outgoingClipId: t.outgoingClipId,
      incomingClipId: t.incomingClipId,
      durationMs: t.durationMs,
      alignment: t.alignment,
      easing: t.easing,
      params: { ...t.params },
      // Colors → R/G/B channels, toggles → 0/1, selects → option index,
      // ranges verbatim. See transitions/params.ts for the contract.
      resolvedControls: resolveUniformBag(
        getTransitionDef(t.kind),
        t.params,
        TRANSITION_DEFAULT_UNIFORMS[t.kind],
      ),
      reverse: t.reverse,
      // Editor placement (IN / OUT / BETWEEN) — the native runtime needs it to
      // anchor edge transitions at the correct clip edge and blend against
      // opaque black. Mirrors the engine's inference for legacy data.
      placement: t.placement ?? (t.incomingClipId ? "BETWEEN" : "OUT"),
    }));

  // Canonicalize keyframesByClip (editor names/units → canonical snapshot names/units).
  // Entries for clips no longer in the project (deleted before cleanup existed)
  // are dropped — the native runtime's validator hard-rejects orphaned keyframes.
  const clipsById = new Map(clips.map((c) => [c.id, c]));
  const keyframesByClip: Record<string, Record<string, ExportKeyframeTrack>> = {};
  for (const [clipId, propMap] of Object.entries(project.keyframesByClip ?? {})) {
    if (!clipsById.has(clipId)) {
      console.warn(`[Snapshot] Dropping orphaned keyframe tracks for deleted clip ${clipId}`);
      continue;
    }
    keyframesByClip[clipId] = canonicalizeClipKeyframes(clipId, propMap, clipsById.get(clipId), width, height);
  }

  // Copy fonts (strip to essentials). Runtime font data is keyed by `family`;
  // `name` is the legacy alias. Emit the resolved family so the runtime can
  // match fonts by family name.
  //
  // Also merge in font definitions for every family actually referenced by a
  // text/caption clip but missing from the project font registry (e.g. local
  // fontsource fonts like "Great Vibes"). Without this the runtime never
  // receives the bytes and silently falls back. For definitions without a
  // TTF url we derive a Google Fonts GitHub TTF url so the runtime can
  // download the real font (the runtime only parses TTF/OTF, not woff2).
  const usedFontFamilies = new Set<string>();
  for (const clip of clips) {
    if (clip.type !== "text" && clip.type !== "caption") continue;
    const family = (clip.details as Record<string, unknown> | null | undefined)?.fontFamily;
    if (typeof family === "string" && family.trim()) usedFontFamilies.add(family.trim());
    const wordMap = (clip.details as Record<string, unknown> | null | undefined)?.wordFontFamilies;
    if (wordMap && typeof wordMap === "object") {
      for (const v of Object.values(wordMap as Record<string, unknown>)) {
        if (typeof v === "string" && v.trim()) usedFontFamilies.add(v.trim());
      }
    }
  }

  // ── Per-face font registration ──────────────────────────────────────────
  // The runtime keys each font FILE by (family, weight, style) inferred from
  // its PostScript name, and `get_font` resolves exact → family+weight →
  // family default → bundled fallback. Registering only ONE file per family
  // (the base face) meant an explicitly picked Bold/Italic face was never
  // shipped: exports silently fell back to the base face (or synthesized a
  // 0.22 slant), diverging from the browser preview. Collect every
  // (weight, italic) face the timeline actually requests and register a real
  // TTF for each.
  const weightValue = (w: unknown): number => {
    if (typeof w === "number" && Number.isFinite(w)) return Math.round(w);
    const s = String(w ?? "").trim().toLowerCase();
    const n = Number.parseInt(s, 10);
    if (!Number.isNaN(n)) return n;
    switch (s) {
      case "thin": return 100;
      case "extralight": case "extra-light": case "ultralight": return 200;
      case "light": return 300;
      case "normal": case "regular": return 400;
      case "medium": return 500;
      case "semibold": case "semi-bold": case "demibold": return 600;
      case "bold": return 700;
      case "extrabold": case "extra-bold": case "ultrabold": return 800;
      case "black": case "heavy": return 900;
      default: return 400;
    }
  };
  const WEIGHT_SUFFIX: Record<number, string> = {
    100: "Thin", 200: "ExtraLight", 300: "Light", 400: "Regular",
    500: "Medium", 600: "SemiBold", 700: "Bold", 800: "ExtraBold", 900: "Black",
  };
  const requiredFaces = new Map<string, Set<string>>(); // familyLower → "weight|italic"
  const requireFace = (family: unknown, weight: unknown, style: unknown) => {
    if (typeof family !== "string" || !family.trim()) return;
    const key = family.trim().toLowerCase();
    const set = requiredFaces.get(key) ?? new Set<string>();
    const italic = String(style ?? "").trim().toLowerCase() === "italic";
    set.add(`${weightValue(weight)}|${italic}`);
    requiredFaces.set(key, set);
  };
  for (const clip of clips) {
    if (clip.type !== "text" && clip.type !== "caption") continue;
    const d = (clip.details ?? {}) as Record<string, unknown>;
    requireFace(d.fontFamily, d.fontWeight, d.fontStyle);
    const wWeights = d.wordWeights as Record<string, unknown> | undefined;
    const wStyles = d.wordFontStyles as Record<string, unknown> | undefined;
    const fams = d.wordFontFamilies as Record<string, unknown> | undefined;
    if (fams && typeof fams === "object") {
      for (const [k, v] of Object.entries(fams)) {
        requireFace(v, wWeights?.[k], wStyles?.[k] ?? d.fontStyle);
      }
    }
    // Per-word italic without a per-word family (wordFontStyles only) was
    // previously missed — the loop above only ran when wordFontFamilies
    // existed. Use the clip family as fallback so the italic face is
    // discovered and the native side can synthesize it.
    if (wStyles && typeof wStyles === "object") {
      for (const [k, v] of Object.entries(wStyles)) {
        if (fams && k in (fams as Record<string, unknown>)) continue;
        if (String(v ?? "").trim().toLowerCase() === "italic") {
          requireFace(d.fontFamily, wWeights?.[k] ?? d.fontWeight, v);
        }
      }
    }
  }

  const fontMap = new Map<string, { name: string; postScriptName: string; url?: string }>();
  const registerFont = (name: string, postScriptName: string, url?: string) => {
    const lower = name.toLowerCase();
    if (!fontMap.has(lower)) fontMap.set(lower, { name, postScriptName, url });
    if (postScriptName) {
      const psNorm = normalizeFamily(postScriptName);
      if (psNorm && psNorm !== lower && !fontMap.has(psNorm)) {
        fontMap.set(psNorm, { name, postScriptName, url });
      }
    }
  };

  for (const f of project.fonts ?? []) {
    if (!f.name) continue;
    registerFont(f.name, f.postScriptName ?? "", f.url);
  }

  // Resolve a downloadable TTF url for a font definition: prefer an explicit
  // `.ttf` url, otherwise derive the Google Fonts GitHub raw TTF from the
  // family name / PostScript name ("Great Vibes" → ofl/greatvibes/GreatVibes-Regular.ttf).
  const deriveTtfUrl = (defName: string, postScriptName: string): string => {
    const slug = defName.toLowerCase().replace(/[^a-z0-9]/g, "");
    return `https://raw.githubusercontent.com/google/fonts/main/ofl/${slug}/${postScriptName}.ttf`;
  };

  for (const family of usedFontFamilies) {
    const exact = family.toLowerCase();
    const norm = normalizeFamily(family);
    if (fontMap.has(exact) || fontMap.has(norm)) continue;
    const def = FONT_DEFINITIONS.find((d) => normalizeFamily(d.name) === norm);
    if (!def || def.source === "unavailable") continue;
    const postScriptName = (def.postScriptName && def.postScriptName.trim())
      ? def.postScriptName.trim()
      : `${def.name.replace(/\s+/g, "")}-Regular`;
    const url = def.url && def.url.endsWith(".ttf") ? def.url : deriveTtfUrl(def.name, postScriptName);
    registerFont(def.name, postScriptName, url);
  }

  // ── Font asset sanitization ─────────────────────────────────────────────
  // The native runtime only parses TTF/OTF — a .woff2 entry silently fails
  // to load and falls back to the bundled Inter. Worse, project font entries
  // can carry a STALE url from a previous font pick (family renamed without
  // updating fontUrl), so "Great Vibes" arrived pointing at an Instrument
  // Sans woff2: right family name, wrong bytes. For every registered family
  // whose url is missing / woff2 / inconsistent with its family, replace it
  // with the known-good TTF from FONT_DEFINITIONS (or a derived Google Fonts
  // raw TTF), and align the PostScript name with those bytes.
  for (const [key, entry] of [...fontMap.entries()]) {
    const needsFix =
      !entry.url ||
      (! /\.ttf(\?|#|$)/i.test(entry.url) && ! /\.otf(\?|#|$)/i.test(entry.url));
    if (!needsFix) continue;
    const def = FONT_DEFINITIONS.find((d) => normalizeFamily(d.name) === normalizeFamily(entry.name));
    if (!def || def.source === "unavailable") continue;
    const catalogFace = FONTS.find(
      (face) =>
        face.postScriptName === entry.postScriptName &&
        normalizeFamily(face.family) === normalizeFamily(entry.name),
    );
    const postScriptName = catalogFace?.postScriptName ??
      ((def.postScriptName && def.postScriptName.trim())
        ? def.postScriptName.trim()
        : `${def.name.replace(/\s+/g, "")}-Regular`);
    const fixedUrl =
      catalogFace?.url && /\.(ttf|otf)(\?|#|$)/i.test(catalogFace.url)
        ? catalogFace.url
        : def.url && def.url.endsWith(".ttf")
          ? def.url
          : deriveTtfUrl(def.name, postScriptName);
    if (fixedUrl !== entry.url || postScriptName !== entry.postScriptName) {
      console.warn(`[Snapshot] Fixing font asset for "${entry.name}": ${entry.url ?? "(none)"} → ${fixedUrl}`);
    }
    const fixed = { ...entry, postScriptName, url: fixedUrl };
    fontMap.set(key, fixed);
  }

  const fonts = [...fontMap.values()];

  // ── Missing-face expansion ──────────────────────────────────────────────
  // For every (family, weight, italic) face the timeline requires but the
  // registry does not carry, register the face's real TTF (FONT_DEFINITIONS
  // url, else a derived Google Fonts raw TTF) so the runtime can load the
  // exact face instead of falling back to the base file.
  const famDef = (familyLower: string) =>
    FONT_DEFINITIONS.find((d) => normalizeFamily(d.name).toLowerCase() === familyLower);
  const psHasItalic = (ps: string) => /italic|oblique/i.test(ps);
  const psWeight = (ps: string): number | null => {
    const lower = ps.toLowerCase();
    if (/-thin\b|-thin$|thin-/.test(lower)) return 100;
    if (/extralight|ultralight/.test(lower)) return 200;
    if (/light/.test(lower)) return 300;
    if (/medium/.test(lower)) return 500;
    if (/semibold|demibold|semi-bold/.test(lower)) return 600;
    if (/extrabold|ultrabold/.test(lower)) return 800;
    if (/black|heavy/.test(lower)) return 900;
    if (/bold/.test(lower)) return 700;
    if (/regular|book|normal/.test(lower)) return 400;
    return null;
  };
  for (const [familyLower, faces] of requiredFaces) {
    for (const faceKey of faces) {
      const [wStr, italStr] = faceKey.split("|");
      const weight = Number.parseInt(wStr, 10) || 400;
      const italic = italStr === "true";
      const alreadyCovered = fonts.some((f) => {
        if (normalizeFamily(f.name).toLowerCase() !== familyLower) return false;
        const ps = f.postScriptName || "";
        const w = psWeight(ps);
        const italicOk = !italic || psHasItalic(ps);
        const weightOk =
          weight === 400 ? w === null || w === 400 || w === weight : w === null || w === weight;
        return italicOk && weightOk;
      });
      if (alreadyCovered) continue;
      // Prefer the face asset registry over guessed Google Fonts paths.
      // Deriving `ofl/<family>` is not portable (Roboto lives under
      // `apache/`), and weight/style names are not uniform. The catalog is
      // the same list the editor preview uses, so selecting Bold Italic now
      // resolves to the same bytes in preview and export.
      const catalogFace = findCatalogFace(
        familyLower,
        weight,
        italic ? "italic" : "normal",
        FONTS,
      );
      if (catalogFace?.url && /\.(ttf|otf)(\?|#|$)/i.test(catalogFace.url)) {
        fonts.push({
          name: catalogFace.family,
          postScriptName: catalogFace.postScriptName,
          url: catalogFace.url,
        });
        continue;
      }
      const def = famDef(familyLower);
      if (!def || def.source === "unavailable") continue;
      // Only true variable fonts (name contains "Variable") have no
      // downloadable per-style TTF — the native side synthesizes italic
      // via the 0.22 faux slant. Non-variable local fonts like Poppins,
      // Lato, Roboto etc. DO have a real Italic TTF on the Google Fonts
      // raw repo and must be fetched, otherwise exports silently fall
      // back to faux (visibly weaker than Preview's real italic).
      const isVariable = /variable/i.test(def.name);
      if (def.source === "local" && isVariable) continue;
      // Google Fonts names weight-400 italic as `Family-Italic.ttf`, not
      // `Family-RegularItalic.ttf` (the repo has no RegularItalic file).
      let ps: string;
      if (italic && weight === 400) {
        ps = `${def.name.replace(/\s+/g, "")}-Italic`;
      } else {
        const suffix = WEIGHT_SUFFIX[weight] ?? "Regular";
        ps = `${def.name.replace(/\s+/g, "")}-${suffix}${italic ? "Italic" : ""}`;
      }
      const url = def.url && def.url.endsWith(".ttf")
        ? def.url
        : deriveTtfUrl(def.name, ps);
      fonts.push({ name: def.name, postScriptName: ps, url });
    }
  }

  const snapshot: ExportSnapshot = {
    version: SNAPSHOT_VERSION,
    evaluatorVersion: EVALUATOR_VERSION,
    sceneRevision: 0,
    id: project.id,
    name: project.name,
    fps,
    fpsNum,
    fpsDen,
    width,
    height,
    // D9: carry the sequence pixel aspect (gcd-canonicalized). Absent =
    // square; invalid components degrade to absent, never a bogus ratio.
    pixelAspect: (() => {
      const pa = rootSeq.pixelAspect;
      if (!pa || !Number.isInteger(pa.num) || !Number.isInteger(pa.den) || pa.num <= 0 || pa.den <= 0) return undefined;
      const g = gcd(pa.num, pa.den);
      return { num: pa.num / g, den: pa.den / g };
    })(),
    // Phase 4 D5: wire carries the effective duration (max of stored and
    // ceiled root-track content end), never the raw stored field alone.
    durationMs: (() => {
      const rootTracks = new Set(rootSeq.trackIds ?? []);
      let maxEnd = 0;
      for (const c of Object.values(project.clips ?? {})) {
        if (!rootTracks.has(c?.trackId)) continue;
        const to = c?.display?.to;
        if (typeof to === "number" && to > maxEnd) maxEnd = to;
      }
      const contentEnd = maxEnd > 0 ? Math.ceil(maxEnd) : 0;
      const stored = typeof rootSeq.duration === "number" && Number.isFinite(rootSeq.duration) && rootSeq.duration > 0 ? rootSeq.duration : 0;
      const eff = Math.max(stored, contentEnd);
      return eff > 0 ? eff : 10000;
    })(),
    startFrame,
    endFrame,
    totalFrames,
    background: project.background ?? { type: "color", value: "#000000" },
    tracks,
    clips,
    transitions,
    keyframesByClip,
    fonts,
    globalGrading: project.globalGrading ?? { enabled: false, params: {} },
    master_volume: typeof project.masterVolume === "number" && Number.isFinite(project.masterVolume) ? project.masterVolume : 1,
  };

  // Passive tracer — records if debug enabled, no-op otherwise
  recordSnapshot(snapshot);

  return snapshot;
}

/**
 * Deep copy clip details. Handles nested objects/arrays.
 * Preserves: text, words, fontSize, fontFamily, color, animations,
 * effects, presetSlug, customProps, crop, masks, playbackRate, volume, etc.
 */
function deepCopyDetails(details: Record<string, unknown>): Record<string, unknown> {
  const copy: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(details)) {
    if (value === undefined || value === null) {
      copy[key] = value;
    } else if (Array.isArray(value)) {
      copy[key] = value.map((item) => {
        if (item && typeof item === "object" && !Array.isArray(item)) {
          return { ...(item as Record<string, unknown>) };
        }
        return item;
      });
    } else if (typeof value === "object") {
      copy[key] = { ...(value as Record<string, unknown>) };
    } else {
      copy[key] = value;
    }
  }
  return copy;
}
