/**
 * rack-target.ts — resolve `selectedRackEffectId` against all three scopes.
 *
 * The rack and the inspector's chain list use the same ids:
 *   "<id>"         → a clip effect or a track-chain effect (track wins, it
 *                    is namespaced by its own nanoid)
 *   "range:<id>"   → a range-attachment id on the selected clip
 *
 * Returns null when the selection doesn't resolve in the current context —
 * callers render their empty state, never a stale effect.
 */

import type { AppliedEffect } from "../../data/video-effects";
import type { Clip, Track } from "../../engine/engine-core";
import {
  getClipRangeEffects,
  type RangeEffectAttachment,
} from "../../engine/range-effects";

export type RackTarget =
  | { kind: "clip"; effect: AppliedEffect }
  | { kind: "range"; attachment: RangeEffectAttachment; effect: AppliedEffect }
  | { kind: "track"; trackId: string; effect: AppliedEffect };

/**
 * Flattened DSP-order id list of everything the chain list shows, CLIP →
 * RANGE → TRACK — the single ordering used for selection fallbacks.
 */
export function orderedRackRows(
  track: Track | null,
  contextClip: Clip | null,
): string[] {
  const ids: string[] = [];
  const clipChain = (contextClip?.appliedEffects ??
    ((contextClip?.details as { appliedEffects?: AppliedEffect[] } | undefined)?.appliedEffects ??
      [])) as AppliedEffect[];
  for (const e of clipChain) ids.push(e.id);
  if (contextClip) {
    for (const att of getClipRangeEffects(contextClip)) ids.push(`range:${att.id}`);
  }
  for (const e of (track?.appliedEffects ?? []) as AppliedEffect[]) ids.push(e.id);
  return ids;
}

/**
 * Selection fallback after a removal: prefer the row that followed the
 * removed one (DSP order), else the one before it, else the first row,
 * else null (chain is empty).
 */
export function nextSelectionAfterRemoval(rows: string[], removedId: string): string | null {
  const idx = rows.indexOf(removedId);
  if (idx < 0) return rows[0] ?? null;
  return rows[idx + 1] ?? rows[idx - 1] ?? null;
}

export function resolveRackTarget(
  selectedRackEffectId: string | null,
  ctx: { track: Track | null; contextClip: Clip | null },
): RackTarget | null {
  const selId = selectedRackEffectId;
  if (!selId) return null;

  const { track, contextClip } = ctx;

  if (selId.startsWith("range:")) {
    const rangeId = selId.slice("range:".length);
    if (!contextClip) return null;
    const attachment = getClipRangeEffects(contextClip).find((a) => a.id === rangeId);
    if (!attachment) return null;
    return { kind: "range", attachment, effect: attachmentPseudoEffect(attachment) };
  }

  const trackEffect = (track?.appliedEffects ?? []).find((e) => e.id === selId);
  if (trackEffect && track?.id) {
    return { kind: "track", trackId: track.id, effect: trackEffect as AppliedEffect };
  }

  const clipChain = (contextClip?.appliedEffects ??
    ((contextClip?.details as { appliedEffects?: AppliedEffect[] } | undefined)?.appliedEffects ??
      [])) as AppliedEffect[];
  const clipEffect = clipChain.find((e) => e.id === selId);
  if (clipEffect) return { kind: "clip", effect: clipEffect };

  return null;
}

export function attachmentPseudoEffect(att: RangeEffectAttachment): AppliedEffect {
  return { id: att.id, kind: att.kind, params: att.params, enabled: att.enabled };
}
