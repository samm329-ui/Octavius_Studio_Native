/**
 * FilmCraft adoption — pure command/plan builders.
 *
 * No React, no store. Every function returns explicit commands or nothing;
 * invalid states return empty arrays instead of inventing a "best guess" edit.
 */

import type { EditorCommand, Project } from "../engine/engine-core";
import {
  addClip,
  addTrack,
  clearMarks,
  linkClips,
  rippleDelete,
  setClipLabel,
  setMarkIn,
  setMarkOut,
  setPlayhead,
  setVolume,
  splitClip,
  updateDetails,
  updateTransform,
} from "../engine/commands";
import type { AdoptionContext, ClipRef } from "./plan";
import { gapRegions } from "./plan";
import { createTrack } from "../engine/engine-core";
import { DEFAULT_CAPTION_SCALE } from "../constants/constants";

export function activeClip(ctx: AdoptionContext): ClipRef | null {
  return ctx.selectedIds[0] ? ctx.clips[ctx.selectedIds[0]] ?? null : null;
}

export function rangeFrom(ctx: AdoptionContext): { from: number; to: number } | null {
  if (ctx.markIn != null && ctx.markOut != null && ctx.markOut > ctx.markIn) {
    return { from: ctx.markIn, to: ctx.markOut };
  }
  const clips = ctx.selectedIds.map((id) => ctx.clips[id]).filter(Boolean) as ClipRef[];
  if (clips.length === 0) return null;
  const from = Math.min(...clips.map((c) => c.from));
  const to = Math.max(...clips.map((c) => c.to));
  return to > from ? { from, to } : null;
}

/** Markers > Mark Clip / Mark Selection. */
export function markCommands(ctx: AdoptionContext, mode: "clip" | "selection"): EditorCommand[] {
  const clips = mode === "clip"
    ? [activeClip(ctx)].filter((c): c is ClipRef => !!c)
    : ctx.selectedIds.map((id) => ctx.clips[id]).filter(Boolean) as ClipRef[];
  if (clips.length === 0) return [];
  const from = Math.min(...clips.map((c) => c.from));
  const to = Math.max(...clips.map((c) => c.to));
  return [setMarkIn(from), setMarkOut(to)];
}

// NOTE: Lift is intentionally NOT implemented and has no menu row. The ripple
// planner bakes displacement into split fragments and does not partition
// keyframes, so a "delete without ripple" built on it would move retained
// material and lose keyframes. Use Extract / Ripple Delete instead.

/** Sequence > Extract: ripple delete the range through the engine planner. */
export function extractCommands(ctx: AdoptionContext): EditorCommand[] {
  const range = rangeFrom(ctx);
  return range ? [rippleDelete([range], { mode: "all-unlocked" })] : [];
}

export function goToGapCommand(ctx: AdoptionContext, direction: "next" | "previous"): EditorCommand | null {
  const gaps = gapRegions(ctx);
  if (!gaps.length) return null;
  const t = ctx.playheadMs;
  const gap = direction === "next"
    ? gaps.find((g) => g.from > t)
    : [...gaps].reverse().find((g) => g.to < t);
  return gap ? setPlayhead(direction === "next" ? gap.from : gap.to) : null;
}

export function clearInCommand(ctx: AdoptionContext): EditorCommand | null {
  return ctx.markIn != null ? setMarkIn(null) : null;
}

export function clearOutCommand(ctx: AdoptionContext): EditorCommand | null {
  return ctx.markOut != null ? setMarkOut(null) : null;
}

export interface MarkerDraft {
  id: string;
  timeMs: number;
  label: string;
  color: "color1" | "color2" | "color3" | "color4";
  type: "sequence" | "clip" | "chapter";
  endTimeMs?: number;
}

export function markerDraft(ctx: AdoptionContext, kind: "range" | "chapter", id: string, label: string): MarkerDraft | null {
  if (kind === "range") {
    const range = rangeFrom(ctx);
    if (!range) return null;
    return { id, timeMs: range.from, endTimeMs: range.to, label, color: "color3", type: "sequence" };
  }
  return { id, timeMs: ctx.playheadMs, label, color: "color4", type: "chapter" };
}

/** The native engine resolves source and canvas geometry. */
export function scaleCommand(
  _ctx: AdoptionContext, clip: ClipRef, mode: "scale" | "fit" | "fill",
): EditorCommand {
  return { type: "FIT_CLIP_TO_CANVAS", payload: { clipId: clip.id, mode } };
}

export function interpolationCommand(clip: ClipRef, value: string): EditorCommand {
  return updateDetails(clip.id, { timeInterpolation: value });
}

export function audioGainCommand(clip: ClipRef, percent: number): EditorCommand {
  return updateDetails(clip.id, { volume: Math.max(0, Math.min(200, percent)) });
}

/** Edit > Paste Attributes / Remove Attributes. Flags are explicit, never implicit. */
export interface AttributeFlags {
  transform: boolean;
  opacity: boolean;
  label: boolean;
  volume: boolean;
  effects: boolean;
}

export interface AttributeSource {
  transform?: Record<string, unknown>;
  details?: Record<string, unknown>;
  label?: string;
  appliedEffects?: unknown[];
}

export function attributeCommands(
  ctx: AdoptionContext, source: AttributeSource, flags: AttributeFlags, remove: boolean,
): EditorCommand[] {
  if (!ctx.selectedIds.length || !Object.values(flags).some(Boolean)) return [];
  return [{ type: "APPLY_CLIP_ATTRIBUTES", payload: {
    clipIds: ctx.selectedIds, source: { ...source }, flags: { ...flags }, remove,
  } }];
}

export function clearMarksCommands(ctx: AdoptionContext): EditorCommand[] {
  return ctx.markIn != null || ctx.markOut != null ? [clearMarks()] : [];
}

/** Graphics & Titles > Text / Add Caption at Playhead. */
export function addTextClipCommands(
  ctx: AdoptionContext,
  kind: "text" | "caption",
  id: string,
): EditorCommand[] {
  const wanted = kind === "text" ? "text" : "caption";
  const candidates = ctx.tracks.filter((t) => t.type === wanted);
  let track = candidates[0];
  const created = !track;
  if (!track) track = createTrack(wanted as "text" | "caption", { name: kind === "text" ? "T1" : "S1", order: ctx.tracks.length });
  const from = kind === "caption" ? ctx.playheadMs : 0;
  const clip = {
    id,
    trackId: track.id,
    type: wanted,
    name: kind === "text" ? "Text" : "Caption",
    display: { from, to: from + 5000 },
    trim: { from: 0, to: 5000 },
    transform: {
      x: 0, y: 0, scaleX: DEFAULT_CAPTION_SCALE, scaleY: DEFAULT_CAPTION_SCALE,
      rotate: 0, opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5,
    },
    details: {
      text: kind === "text" ? "New Text" : "Caption",
      fontSize: kind === "text" ? 80 : 60,
      color: "#ffffff",
      textAlign: "center",
      scaleX: DEFAULT_CAPTION_SCALE,
      scaleY: DEFAULT_CAPTION_SCALE,
    },
    appliedEffects: [],
    effectIds: [],
    keyframeIds: [],
  } as unknown as Parameters<typeof addClip>[0];
  return [...(created ? [addTrack(track as any)] : []), addClip(clip, track.id)];
}

/**
 * Edit > Paste Insert. Shifts every clip starting at/after the playhead by the
 * clipboard duration, then adds the pasted copies. Returns NOTHING if a clip
 * straddles the playhead (there is no safe insertion point) — the caller shows
 * that reason instead of producing an overlapping timeline.
 */

export { transitionCommand } from "./edit-commands";

