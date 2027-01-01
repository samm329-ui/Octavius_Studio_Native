import { tool, zodSchema } from "ai";
import { z } from "zod";
import {
  engineStore,
  applyTransition,
  updateTransition,
  removeTransition,
  nanoid,
} from "@/features/editor/engine";
import { dispatchEditorCommand } from "@/features/editor/ai/runtime/scoped-dispatch";
import { VIDEO_TRANSITIONS, getTransitionDef, isTransitionDisabled } from "@/features/editor/data/video-transitions";
import { resolveClipStrict, resolutionError } from "./resolve";
import { requiresApproval } from "./approval-policy";

function resolveClipId(ref?: string): { id?: string; error?: { ok: false; error: string } } {
  if (!ref) return {};
  const r = resolveClipStrict(ref);
  if (r.status === "ambiguous") return { error: resolutionError(r, "clips") as any };
  if (!r.match) return { error: { ok: false, error: "Clip not found." } };
  return { id: r.match.id };
}

const ENABLED_TRANSITIONS = VIDEO_TRANSITIONS.filter((t) => !isTransitionDisabled(t.kind));

export function buildTransitionTools() {
  return {
    list_transitions: tool({
      description:
        "List ALL transitions the editor supports (104 kinds, the real registry). Each entry has kind, display name, category, default duration (seconds) and the parameters it accepts. Use this before apply_transition so you send a valid kind + params.",
      inputSchema: zodSchema(z.object({})),
      needsApproval: requiresApproval("list_transitions"),
      execute: async () => ({
        ok: true,
        count: ENABLED_TRANSITIONS.length,
        transitions: ENABLED_TRANSITIONS.map((t) => ({
          kind: t.kind,
          name: t.name,
          category: (t as any).category,
          defaultDurationSec: (t as any).defaultDuration,
          controls: (t as any).controls ?? null,
        })),
      }),
    }),

    apply_transition: tool({
      description:
        "Apply a transition between two adjacent clips on the same track (or a lead-in/out when incomingClipId is omitted). kind must be one of the 104 from list_transitions. durationMs in milliseconds; alignment/easing/placement/reverse and a params object customize it (see a transition's controls).",
      inputSchema: zodSchema(
        z.object({
          outgoingClipId: z.string().optional(),
          outgoingClipName: z.string().optional(),
          incomingClipId: z.string().optional(),
          incomingClipName: z.string().optional(),
          kind: z.string().min(1),
          durationMs: z.number().optional(),
          alignment: z.enum(["center", "start", "end"]).optional(),
          easing: z.enum(["linear", "ease-in", "ease-out", "ease-in-out", "spring"]).optional(),
          placement: z.string().optional(),
          reverse: z.boolean().optional(),
          params: z.record(z.any()).optional(),
        }),
      ),
      needsApproval: requiresApproval("apply_transition"),
      execute: async ({ outgoingClipId, outgoingClipName, incomingClipId, incomingClipName, kind, durationMs, alignment, easing, placement, reverse, params }) => {
        const def = getTransitionDef(kind);
        if (!def || isTransitionDisabled(kind)) {
          return { ok: false, error: `Unknown or disabled transition kind "${kind}". Call list_transitions for valid kinds.` };
        }
        const out = resolveClipId(outgoingClipId ?? outgoingClipName);
        if (out.error) return out.error;
        if (!out.id) return { ok: false, error: "Provide outgoingClipId or outgoingClipName." };
        let incId: string | null = null;
        if (incomingClipId || incomingClipName) {
          const inc = resolveClipId(incomingClipId ?? incomingClipName);
          if (inc.error) return inc.error;
          incId = inc.id ?? null;
        }
        const dur = durationMs ?? Math.round(((def as any).defaultDuration ?? 0.5) * 1000);
        const transitionId = nanoid();
        const options: Record<string, unknown> = { transitionId };
        if (alignment) options.alignment = alignment;
        if (easing) options.easing = easing;
        if (placement) options.placement = placement;
        if (reverse !== undefined) options.reverse = reverse;
        const applyCmd = applyTransition(out.id, incId, kind, dur, params ?? {}, options);
        const applied = await dispatchEditorCommand(applyCmd);
        if (applied !== true) return { ok: false, error: "Native transition creation could not be confirmed." };
        return {
          ok: true,
          verified: true,
          transitionId,
          kind,
          durationMs: dur,
          outgoingClipId: out.id,
          incomingClipId: incId,
        };
      },
    }),

    update_transition: tool({
      description: "Update an existing transition's duration, alignment, easing, placement, reverse or params by transition id.",
      inputSchema: zodSchema(
        z.object({
          transitionId: z.string(),
          durationMs: z.number().optional(),
          alignment: z.enum(["center", "start", "end"]).optional(),
          easing: z.enum(["linear", "ease-in", "ease-out", "ease-in-out", "spring"]).optional(),
          placement: z.string().optional(),
          reverse: z.boolean().optional(),
          params: z.record(z.any()).optional(),
        }),
      ),
      needsApproval: requiresApproval("update_transition"),
      execute: async ({ transitionId, durationMs, alignment, easing, placement, reverse, params }) => {
        const changes: Record<string, unknown> = {};
        if (durationMs !== undefined) changes.durationMs = durationMs;
        if (alignment !== undefined) changes.alignment = alignment;
        if (easing !== undefined) changes.easing = easing;
        if (placement !== undefined) changes.placement = placement;
        if (reverse !== undefined) changes.reverse = reverse;
        if (params !== undefined) changes.params = params;
        const updateCmd = updateTransition(transitionId, changes as never);
        const applied = await dispatchEditorCommand(updateCmd);
        if (applied !== true) return { ok: false, error: "Native transition update could not be confirmed." };
        return { ok: true, verified: true, transitionId };
      },
    }),

    remove_transition: tool({
      description: "Remove a transition by its id (returned by apply_transition or listable via the project state).",
      inputSchema: zodSchema(z.object({ transitionId: z.string() })),
      needsApproval: requiresApproval("remove_transition"),
      execute: async ({ transitionId }) => {
        const removeCmd = removeTransition(transitionId);
        const applied = await dispatchEditorCommand(removeCmd);
        if (applied !== true) return { ok: false, error: "Native transition removal could not be confirmed." };
        return { ok: true, verified: true, transitionId };
      },
    }),
  };
}
