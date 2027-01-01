import { tool, zodSchema } from "ai";
import { z } from "zod";
import { applyEffect, removeEffect, updateEffectParams, nanoid } from "@/features/editor/engine";
import { resolveClipStrict, resolutionError } from "./resolve";
import { requiresApproval } from "./approval-policy";
import {
  VIDEO_EFFECTS,
  getEffectDef,
  isEffectDisabled,
  type VideoEffectDef,
  type EffectControl,
} from "@/features/editor/data/video-effects";
import {
  getAudioEffectDef,
  isAudioEffectChainable,
  defaultAudioParams,
} from "@/features/editor/data/audio-effects";
import { dispatchAndReadNativeProject, dispatchEditorCommand } from "@/features/editor/ai/runtime/scoped-dispatch";

type AnyEffectDef = VideoEffectDef | NonNullable<ReturnType<typeof getAudioEffectDef>>;

function isAudioKind(kind: string): boolean {
  return Boolean(getAudioEffectDef(kind));
}

/** Resolve a kind against BOTH registries (video first, then audio DSP). */
function resolveEffectDef(kind: string): { def?: AnyEffectDef; domain: "video" | "audio" } {
  const v = getEffectDef(kind);
  if (v && !isEffectDisabled(kind)) return { def: v, domain: "video" };
  const a = getAudioEffectDef(kind);
  if (a && a.status === "production" && isAudioEffectChainable(kind)) return { def: a, domain: "audio" };
  return { domain: "video" };
}

function controlOptionValues(control: EffectControl): string[] | undefined {
  if (!Array.isArray(control.options)) return undefined;
  return control.options.map((o) =>
    typeof o === "string" ? o : (o as { value: string }).value,
  );
}

function describeControls(def: AnyEffectDef): Array<{
  key: string;
  type: string;
  min?: number;
  max?: number;
  step?: number;
  options?: string[];
}> {
  return ((def as VideoEffectDef).controls ?? []).map((c: EffectControl) => ({
    key: c.key,
    type: c.type,
    ...(typeof c.min === "number" ? { min: c.min } : {}),
    ...(typeof c.max === "number" ? { max: c.max } : {}),
    ...(typeof c.step === "number" ? { step: c.step } : {}),
    ...(controlOptionValues(c) ? { options: controlOptionValues(c) } : {}),
  }));
}

function validateParams(def: AnyEffectDef, params: Record<string, unknown>): { ok: true } | { ok: false; error: string } {
  const controls = ((def as VideoEffectDef).controls ?? []) as EffectControl[];
  for (const [key, value] of Object.entries(params)) {
    const control = controls.find((c) => c.key === key);
    if (!control) continue; // unknown keys are ignored rather than rejected
    if (control.type === "range") {
      const n = Number(value);
      if (Number.isNaN(n)) return { ok: false, error: `Param "${key}" must be a number.` };
      if (typeof control.min === "number" && n < control.min)
        return { ok: false, error: `Param "${key}" must be >= ${control.min}.` };
      if (typeof control.max === "number" && n > control.max)
        return { ok: false, error: `Param "${key}" must be <= ${control.max}.` };
    } else if (control.type === "select") {
      const allowed = controlOptionValues(control);
      if (allowed && !allowed.includes(String(value)))
        return { ok: false, error: `Param "${key}" must be one of: ${allowed.join(", ")}.` };
    } else if (control.type === "toggle") {
      if (typeof value !== "boolean")
        return { ok: false, error: `Param "${key}" must be a boolean.` };
    }
  }
  return { ok: true };
}

export function buildEffectsTools() {
  return {
    get_available_effects: tool({
      description:
        "List the effects the editor actually supports, with each effect's tunable parameters (type, min, max, options). domain: 'video' (default), 'audio' (DSP: EQ, compressor, limiter, noise reduction, reverb, pitch...), or 'all'. Use this before apply_effect so you send valid kinds and params.",
      inputSchema: zodSchema(z.object({ domain: z.enum(["video", "audio", "all"]).optional() })),
      needsApproval: requiresApproval("get_available_effects"),
      execute: async ({ domain }) => {
        const d = domain ?? "video";
        const out: Array<{ kind: string; name: string; category: string; domain: string; controls: ReturnType<typeof describeControls> }> = [];
        if (d !== "audio") {
          for (const e of VIDEO_EFFECTS.filter((e) => !isEffectDisabled(e.kind))) {
            out.push({ kind: e.kind, name: e.name, category: e.category, domain: "video", controls: describeControls(e) });
          }
        }
        if (d !== "video") {
          for (const e of (await import("@/features/editor/data/audio-effects")).AUDIO_EFFECTS.filter(
            (e) => e.status === "production" && isAudioEffectChainable(e.kind),
          )) {
            out.push({ kind: e.kind, name: e.name, category: e.category, domain: "audio", controls: describeControls(e) });
          }
        }
        return { ok: true, count: out.length, effects: out };
      },
    }),

    apply_effect: tool({
      description:
        "Apply a visual or audio effect to a clip. Identify the clip by clipId or use the selected clip. Pass a kind from get_available_effects (video AND audio kinds both valid) and optional params. Invalid kinds/params are rejected with guidance.",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          kind: z.string().min(1),
          params: z.record(z.any()).optional(),
        }),
      ),
      needsApproval: requiresApproval("apply_effect"),
      execute: async ({ clipId, kind, params }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };

        const { def, domain } = resolveEffectDef(kind);
        if (!def) {
          return {
            ok: false,
            error: `Unknown or disabled effect kind "${kind}". Call get_available_effects (domain 'all') for valid kinds.`,
          };
        }
        let clean = params ?? {};
        if (domain === "audio") {
          clean = { ...defaultAudioParams(def as never), ...clean };
        }
        const v = validateParams(def, clean);
        if (!v.ok) return { ok: false, error: v.error };

        const effectId = nanoid();
        const project = await dispatchAndReadNativeProject(applyEffect(r.match.id, kind, clean, effectId));
        if (!project) return { ok: false, error: "Native effect edit could not be confirmed." };
        const clip = project.clips[r.match.id];
        const applied = clip?.appliedEffects?.some((e) => e.id === effectId);
        if (!applied) return { ok: false, error: "The applied effect could not be verified." };
        return {
          ok: true,
          verified: Boolean(applied),
          clipId: r.match.id,
          effectId,
          kind,
          domain,
        };
      },
    }),

    update_effect: tool({
      description:
        "Update the parameters of an already-applied effect on a clip (video or audio). Identify the effect by effectId, or by kind to target the first matching effect. Pass a params object matching the effect's controls (see get_available_effects).",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          effectId: z.string().optional(),
          kind: z.string().optional(),
          params: z.record(z.any()),
        }),
      ),
      needsApproval: requiresApproval("update_effect"),
      execute: async ({ clipId, effectId, kind, params }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const targetId =
          effectId ?? (kind ? r.match.appliedEffects.find((e) => e.kind === kind)?.id : r.match.appliedEffects[0]?.id);
        if (!targetId) return { ok: false, error: "No matching effect found." };
        const effect = r.match.appliedEffects.find((e) => e.id === targetId);
        if (!effect) return { ok: false, error: "No matching effect found." };
        const { def } = effect ? resolveEffectDef(effect.kind) : { def: undefined };
        if (def) {
          const v = validateParams(def, params);
          if (!v.ok) return { ok: false, error: v.error };
        }
        const applied = await dispatchEditorCommand(updateEffectParams(r.match.id, targetId, params));
        if (applied !== true) return { ok: false, error: "Native effect update could not be confirmed." };
        return { ok: true, verified: true, clipId: r.match.id, effectId: targetId, params };
      },
    }),

    remove_effect: tool({
      description: "Remove an effect from a clip. Identify the effect by effectId, or by kind to remove the first matching effect.",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          effectId: z.string().optional(),
          kind: z.string().optional(),
        }),
      ),
      needsApproval: requiresApproval("remove_effect"),
      execute: async ({ clipId, effectId, kind }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const targetId =
          effectId ??
          (kind ? r.match.appliedEffects.find((e) => e.kind === kind)?.id : r.match.appliedEffects[0]?.id);
        if (!targetId) return { ok: false, error: "No matching effect found." };
        if (!r.match.appliedEffects.some((e) => e.id === targetId))
          return { ok: false, error: "No matching effect found." };
        const applied = await dispatchEditorCommand(removeEffect(r.match.id, targetId));
        if (applied !== true) return { ok: false, error: "Native effect removal could not be confirmed." };
        return {
          ok: true,
          verified: true,
          clipId: r.match.id,
          effectId: targetId,
        };
      },
    }),
  };
}

// isAudioKind retained for callers that need a cheap audio-kind check.
export { isAudioKind };
