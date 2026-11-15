/**
 * engine/range-effects.ts
 * ─────────────────────────────────────────────────────────────────────────────
 * Time-windowed ("range") audio effect attachments for clip instances.
 *
 * A range effect is an ordinary audio effect instance bound to ONE window of
 * ONE clip — non-destructively, without touching the remainder of the clip,
 * and without touching other timeline instances of the same source asset.
 * Attachments are stored on the clip's `details.rangeEffects` (JSON), flow
 * into the native snapshot verbatim, and are rendered natively by both the
 * export mixer and the session's clip render (see `ner-audio::range_effects`).
 *
 * Window semantics:
 *   - `startMs`/`endMs` are CLIP-LOCAL milliseconds (0 = visible clip start).
 *   - They are clamped to the clip's visible duration at write time.
 *   - The native renderer interprets the window against the trimmed,
 *     rate-converted buffer (1:1 for rate == 1).
 *
 * Undo: every mutation dispatches UPDATE_CLIP through the engine reducer
 * (one history entry per operation). Native DSP is pushed via the coalesced
 * `syncAudioClipRangeEffects` bridge — never per pointermove.
 */

import { nanoid } from "./engine-core";
import type { Clip, EditorCommand } from "./engine-core";
import { updateDetails } from "./commands";
import { syncAudioClipRangeEffects } from "../bridge/audio-param-sync";

export interface RangeEffectAttachment {
  id: string;
  kind: string;
  params: Record<string, number | string | boolean>;
  enabled: boolean;
  startMs: number;
  endMs: number;
  /** Optional time-frequency band recorded by the spectrogram selection.
   *  Preserved verbatim; the current native stages process full-band audio. */
  spectralLowHz?: number;
  spectralHighHz?: number;
}

const isRecord = (v: unknown): v is Record<string, unknown> =>
  !!v && typeof v === "object" && !Array.isArray(v);

const num = (v: unknown): number | null => {
  const n = typeof v === "string" ? Number.parseFloat(v) : typeof v === "number" ? v : NaN;
  return Number.isFinite(n) ? n : null;
};

/** Parse the persisted `rangeEffects` array defensively (never throws).
 *  Malformed entries are dropped — guessing a window would be worse. */
export function parseRangeEffects(raw: unknown): RangeEffectAttachment[] {
  if (!Array.isArray(raw)) return [];
  const out: RangeEffectAttachment[] = [];
  for (const item of raw) {
    if (!isRecord(item)) continue;
    const id = typeof item.id === "string" && item.id.trim() ? item.id.trim() : null;
    const kind = typeof item.kind === "string" && item.kind.trim() ? item.kind.trim() : null;
    const startMs = num(item.startMs);
    const endMs = num(item.endMs);
    if (!id || !kind || startMs == null || endMs == null) continue;
    const s = Math.max(0, startMs);
    const e = Math.max(0, endMs);
    // Fail closed like the native parser: unordered windows are dropped,
    // never silently swapped — the persisted form is always ordered.
    if (e <= s) continue;
    const rawParams = isRecord(item.params) ? item.params : {};
    const params: Record<string, number | string | boolean> = {};
    for (const [k, v] of Object.entries(rawParams)) {
      if (typeof v === "number" || typeof v === "string" || typeof v === "boolean") {
        params[k] = v;
      }
    }
    const attachment: RangeEffectAttachment = {
      id,
      kind,
      params,
      enabled: item.enabled !== false,
      startMs: s,
      endMs: e,
    };
    const lo = num(item.spectralLowHz);
    const hi = num(item.spectralHighHz);
    if (lo != null && lo >= 0) attachment.spectralLowHz = lo;
    if (hi != null && hi >= 0) attachment.spectralHighHz = hi;
    out.push(attachment);
  }
  return out;
}

/** The clip's range effects, in application order. */
export function getClipRangeEffects(clip: Clip | null | undefined): RangeEffectAttachment[] {
  if (!clip) return [];
  return parseRangeEffects(clip.details?.rangeEffects);
}

/** Clamp an attachment's window to the clip's visible duration. */
export function clampRangeToClip(
  att: RangeEffectAttachment,
  clip: Clip,
): RangeEffectAttachment {
  const visible = Math.max(0, (clip.display?.to ?? 0) - (clip.display?.from ?? 0));
  const startMs = Math.max(0, Math.min(att.startMs, visible));
  const endMs = Math.max(startMs, Math.min(att.endMs, visible));
  if (startMs === att.startMs && endMs === att.endMs) return att;
  return { ...att, startMs, endMs };
}

/** The timeline-absolute window of an attachment on `clip`. */
export function rangeToTimeline(
  att: RangeEffectAttachment,
  clip: Clip,
): { from: number; to: number } {
  const base = clip.display?.from ?? 0;
  return { from: base + att.startMs, to: base + att.endMs };
}

export function timelineToRange(
  fromMs: number,
  toMs: number,
  clip: Clip,
): { startMs: number; endMs: number } {
  const base = clip.display?.from ?? 0;
  const visible = Math.max(0, (clip.display?.to ?? 0) - base);
  const startMs = Math.max(0, Math.min(fromMs, toMs) - base);
  const endMs = Math.min(visible, Math.max(fromMs, toMs) - base);
  return { startMs, endMs };
}

const validateAndCoerce = (
  effects: RangeEffectAttachment[],
  clip: Clip,
): RangeEffectAttachment[] =>
  effects
    .map((e) => clampRangeToClip(e, clip))
    .filter((e) => e.endMs > e.startMs);

/** Dispatch the full replacement. `sync` mirrors into the native session. */
export function setClipRangeEffects(
  dispatch: (cmd: EditorCommand) => void,
  clip: Clip,
  effects: RangeEffectAttachment[],
): void {
  const next = validateAndCoerce(effects, clip);
  dispatch(updateDetails(clip.id, { rangeEffects: next }));
  syncAudioClipRangeEffects(clip.id, next as unknown as Record<string, unknown>[]);
}

export function addRangeEffect(
  dispatch: (cmd: EditorCommand) => void,
  clip: Clip,
  kind: string,
  params: Record<string, number | string | boolean>,
  startMs: number,
  endMs: number,
  spectral?: { lowHz?: number; highHz?: number },
): void {
  const existing = getClipRangeEffects(clip);
  const attachment: RangeEffectAttachment = {
    id: `rf-${nanoid().slice(0, 10)}`,
    kind,
    params,
    enabled: true,
    startMs: Math.max(0, Math.min(startMs, endMs)),
    endMs: Math.max(0, Math.max(startMs, endMs)),
  };
  if (spectral && Number.isFinite(spectral.lowHz ?? NaN)) {
    attachment.spectralLowHz = Math.max(0, spectral.lowHz as number);
  }
  if (spectral && Number.isFinite(spectral.highHz ?? NaN)) {
    attachment.spectralHighHz = Math.max(0, spectral.highHz as number);
  }
  setClipRangeEffects(dispatch, clip, [...existing, attachment]);
}

export function removeRangeEffect(
  dispatch: (cmd: EditorCommand) => void,
  clip: Clip,
  attachmentId: string,
): void {
  const existing = getClipRangeEffects(clip);
  setClipRangeEffects(
    dispatch,
    clip,
    existing.filter((e) => e.id !== attachmentId),
  );
}

export function toggleRangeEffect(
  dispatch: (cmd: EditorCommand) => void,
  clip: Clip,
  attachmentId: string,
): void {
  const existing = getClipRangeEffects(clip);
  setClipRangeEffects(
    dispatch,
    clip,
    existing.map((e) => (e.id === attachmentId ? { ...e, enabled: !e.enabled } : e)),
  );
}

export function updateRangeEffectParams(
  dispatch: (cmd: EditorCommand) => void,
  clip: Clip,
  attachmentId: string,
  params: Record<string, number | string | boolean>,
): void {
  const existing = getClipRangeEffects(clip);
  setClipRangeEffects(
    dispatch,
    clip,
    existing.map((e) => (e.id === attachmentId ? { ...e, params } : e)),
  );
}

/** Move an attachment to an absolute index (drag-and-drop reorder). */
export function reorderRangeEffect(
  dispatch: (cmd: EditorCommand) => void,
  clip: Clip,
  attachmentId: string,
  targetIndex: number,
): void {
  const existing = getClipRangeEffects(clip);
  const idx = existing.findIndex((e) => e.id === attachmentId);
  if (idx < 0) return;
  const to = Math.max(0, Math.min(existing.length - 1, Math.round(targetIndex)));
  if (to === idx) return;
  const next = [...existing];
  const [item] = next.splice(idx, 1);
  next.splice(to, 0, item);
  setClipRangeEffects(dispatch, clip, next);
}

export function moveRangeEffect(
  dispatch: (cmd: EditorCommand) => void,
  clip: Clip,
  attachmentId: string,
  direction: -1 | 1,
): void {
  const existing = getClipRangeEffects(clip);
  const idx = existing.findIndex((e) => e.id === attachmentId);
  const target = idx + direction;
  if (idx < 0 || target < 0 || target >= existing.length) return;
  const next = [...existing];
  const [item] = next.splice(idx, 1);
  next.splice(target, 0, item);
  setClipRangeEffects(dispatch, clip, next);
}
