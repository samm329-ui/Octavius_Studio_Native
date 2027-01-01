/**
 * Edit-level command builders split from actions.ts for the 320-line rule.
 */

import type { EditorCommand } from "./../engine/engine-core";
import { applyTransition } from "./../engine/commands";
import { ADOPTED_TRANSITIONS } from "./../data/adopted-transitions/catalog";
import { defaultTransitionParams } from "./../transitions/params";
import { getTransitionDef } from "./../data/video-transitions";
import type { AdoptionContext, ClipRef } from "./plan";

function activeClip(ctx: AdoptionContext): ClipRef | null {
  const id = ctx.selectedIds[0];
  return id ? ctx.clips[id] ?? null : null;
}

/** Sequence > Apply Video Transition… — real first-class transition command. */
export function transitionCommand(
  ctx: AdoptionContext,
  hostKind: string,
  transitionId: string,
): EditorCommand | null {
  const selected = activeClip(ctx);
  const project = ctx.project;
  if (!selected || !project) return null;
  const entry = ADOPTED_TRANSITIONS.find((t) => t.hostKind === hostKind);
  if (!entry) return null;
  const outgoing = project.clips[selected.id];
  if (!outgoing || (outgoing.type !== "video" && outgoing.type !== "image")) return null;
  const incoming = Object.values(project.clips)
    .filter((c) => c.trackId === outgoing.trackId && (c.type === "video" || c.type === "image") && c.display.from >= outgoing.display.to - 1)
    .sort((a, b) => a.display.from - b.display.from)[0];
  const def = getTransitionDef(hostKind);
  return applyTransition(
    outgoing.id,
    incoming?.id ?? null,
    hostKind,
    Math.max(1, entry.defaultDurationMs ?? 500),
    def ? defaultTransitionParams(def) : {},
    { placement: incoming ? "BETWEEN" : "OUT", transitionId },
  );
}
