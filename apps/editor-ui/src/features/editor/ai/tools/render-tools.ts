import { tool, zodSchema } from "ai";
import { z } from "zod";
import { engineStore, applySegmentCache, invalidateSegmentCache, setSelection, type EditorCommand } from "@/features/editor/engine";
import { resolveClipStrict, resolutionError } from "./resolve";
import { requiresApproval } from "./approval-policy";
import { dispatchEditorCommand, dispatchEditorCommands } from "@/features/editor/ai/runtime/scoped-dispatch";

// ── Effect clipboard (mirrors use-effect-clipboard.ts) ────────────────────────
let attributesClipboard: { clipId: string; effects: any[] } | null = null;

export function buildRenderTools() {
  return {
    copy_clip_attributes: tool({
      description:
        "Copy all effects (and optionally transform/color adjustments) from a clip into the agent's attribute clipboard, ready to paste onto other clips. Like the manual 'Copy/Paste Attributes'.",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          includeTransform: z.boolean().default(false),
        }),
      ),
      needsApproval: requiresApproval("copy_clip_attributes"),
      execute: async ({ clipId, includeTransform }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const clip = r.match;
        if (!clip.appliedEffects.length) {
          return { ok: false, error: "This clip has no effects to copy." };
        }
        attributesClipboard = {
          clipId: clip.id,
          effects: clip.appliedEffects.map((e) => ({ ...e })),
        };
        return {
          ok: true,
          verified: true,
          copiedEffects: clip.appliedEffects.length,
          effectKinds: clip.appliedEffects.map((e) => e.kind),
          transform: includeTransform ? clip.transform : undefined,
          note: includeTransform ? "Transform included in clipboard." : "Effects only (pass includeTransform to also copy geometry).",
        };
      },
    }),

    paste_clip_attributes: tool({
      description:
        "Paste previously copied effects (copy_clip_attributes) onto a clip or a collection reference (e.g. 'all clips on V1'). Destructive on the target's existing effects when replace=true (default keeps existing and appends).",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          replace: z.boolean().default(false),
          includeTransform: z.boolean().default(false),
        }),
      ),
      needsApproval: requiresApproval("paste_clip_attributes"),
      execute: async ({ clipId, replace, includeTransform }) => {
        if (!attributesClipboard) {
          return { ok: false, error: "Attribute clipboard is empty — copy_clip_attributes first." };
        }
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const target = r.match;
        const { applyEffect, updateTransform } = await import("@/features/editor/engine/commands");
        const applied: string[] = [];
        let confirmed: boolean | null = null;
        {
          // ONE ordered native batch: the whole attribute paste crosses the
          // boundary together, so the native history gets one entry too.
          const pasteCmds: EditorCommand[] = [];
          if (replace) {
            for (const e of target.appliedEffects) {
              const { removeEffect } = await import("@/features/editor/engine/commands");
              pasteCmds.push(removeEffect(target.id, e.id));
            }
          }
          for (const e of attributesClipboard.effects) {
            // Fresh ids so multiple pastes don't collide with the source clip's effect ids.
            const fresh = { ...e, id: `fx-${Math.random().toString(36).slice(2, 10)}` };
            pasteCmds.push(applyEffect(target.id, e.kind, e.params ?? {}, fresh.id));
            applied.push(e.kind);
          }
          if (includeTransform) {
            const src = engineStore.getState().clips[attributesClipboard.clipId];
            if (src?.transform) pasteCmds.push(updateTransform(target.id, { ...src.transform }));
          }
          confirmed = await dispatchEditorCommands(pasteCmds);
        }
        return { ok: confirmed === true, verified: confirmed === true, clipId: target.id, appliedEffects: confirmed ? applied : [], replaced: replace };
      },
    }),

    mark_clip_rendered: tool({
      description:
        "Pre-render (bake) a clip's effects into a cached segment so playback stays smooth. This is the V2 non-destructive segment cache — same as the manual Render (Local Pre-render) flow. Use after heavy effect stacking on long clips.",
      inputSchema: zodSchema(z.object({ clipId: z.string().optional() })),
      needsApproval: requiresApproval("mark_clip_rendered"),
      execute: async ({ clipId }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        // The actual bake is driven by the render worker host in the UI; the
        // agent wires the clip to the cache with a deterministic id. The bake
        // host picks clips whose previewCacheId is set but hash is pending.
        const cacheId = `agent-seg-${r.match.id}-${Date.now()}`;
        const compositionHash = `agent-${cacheId}`;
        const applied = await dispatchEditorCommand(applySegmentCache([r.match.id], cacheId, compositionHash));
        return {
          ok: applied === true,
          verified: applied === true,
          clipId: r.match.id,
          cacheId,
          note: "Cache wired; the preview pipeline will bake the segment on next playback pass.",
        };
      },
    }),

    invalidate_clip_render: tool({
      description:
        "Drop a clip's baked render cache so it renders live again (use after changing effects on a cached clip, or if playback shows a stale picture).",
      inputSchema: zodSchema(z.object({ clipId: z.string().optional() })),
      needsApproval: requiresApproval("invalidate_clip_render"),
      execute: async ({ clipId }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const applied = await dispatchEditorCommand(invalidateSegmentCache([r.match.id]));
        return { ok: applied === true, verified: applied === true, clipId: r.match.id };
      },
    }),
  };
}
