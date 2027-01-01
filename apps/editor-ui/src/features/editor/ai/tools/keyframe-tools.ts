/**
 * Keyframe tools — deep edition.
 * - Built-in clip properties AND applied-effect parameters (effect.{id}.{param})
 * - Numeric, color and enum/boolean (hold) values
 * - Per-side interpolation (in/out) and bezier handles
 * - Keyframe copy/paste between properties and clips
 * - list_keyframable_properties reports the TRUTH from the property registry
 */
import { tool, zodSchema } from "ai";
import { z } from "zod";
import { engineStore, removeKeyframeTrack, clearKeyframesForClip } from "@/features/editor/engine";
import type { KeyframeTrack, KeyValue, Keyframe } from "@/features/editor/engine/keyframe-engine";
import { BUILTIN_PROPERTIES, resolveEffectParamDef, getPropertyDefault } from "@/features/editor/engine/property-registry";
import { getEffectDef } from "@/features/editor/data/video-effects";
import { getAudioEffectDef } from "@/features/editor/data/audio-effects";
import { resolveClipStrict, resolutionError } from "./resolve";
import { requiresApproval } from "./approval-policy";
import { dispatchEditorCommand } from "@/features/editor/ai/runtime/scoped-dispatch";

const Interp = z.enum(["linear", "bezier", "hold", "ease-in", "ease-out", "ease-in-out"]);

/** Resolve a property spec into a real track + property definition. */
function resolveProperty(
  clipId: string,
  property: string,
): { track: KeyframeTrack | undefined; def: ReturnType<typeof resolveEffectParamDef>; error?: string } {
  const all: Record<string, KeyframeTrack> = engineStore.getState().keyframesByClip?.[clipId] ?? {};
  if (property.startsWith("effect.")) {
    // effect.{effectId}.{paramKey} — effectId may be an applied effect's id or its kind.
    const rest = property.slice("effect.".length);
    const [ref, ...paramParts] = rest.split(".");
    if (!ref || !paramParts.length) {
      return { track: undefined, def: null as never, error: `Malformed effect property "${property}". Use effect.{effectId|kind}.{param}, e.g. effect.blurFx.amount or effect.gaussian-blur.amount.` };
    }
    const paramKey = paramParts.join(".");
    const clip = engineStore.getState().clips[clipId];
    const effect = clip?.appliedEffects.find((e) => e.id === ref) ?? clip?.appliedEffects.find((e) => e.kind === ref);
    if (!effect) {
      return { track: undefined, def: null as never, error: `No applied effect "${ref}" on this clip. Applied: ${clip?.appliedEffects.map((e) => e.kind).join(", ") || "none"}.` };
    }
    const controls = getEffectDef(effect.kind)?.controls ?? getAudioEffectDef(effect.kind)?.controls as never;
    const def = resolveEffectParamDef(effect.id, controls ?? undefined, paramKey);
    return { track: all[`effect.${effect.id}.${paramKey}`], def };
  }
  const def = BUILTIN_PROPERTIES.find((d) => d.id === property);
  if (!def) return { track: undefined, def: null as never, error: `Unknown property "${property}".` };
  return { track: all[property], def };
}

function propertyTrackId(clipId: string, property: string): string {
  if (!property.startsWith("effect.")) return property;
  const rest = property.slice("effect.".length);
  const [ref, ...paramParts] = rest.split(".");
  const clip = engineStore.getState().clips[clipId];
  const effect = clip?.appliedEffects.find((e) => e.id === ref) ?? clip?.appliedEffects.find((e) => e.kind === ref);
  return effect ? `effect.${effect.id}.${paramParts.join(".")}` : property;
}

const ValueSchema = z.union([z.number(), z.string(), z.boolean()]);

export function buildKeyframeTools() {
  return {
    set_keyframe: tool({
      description:
        "Add/update a keyframe. property: a built-in (opacity, positionX/Y, scale, scaleX/Y, rotation, anchorX/Y, volume, blur, brightness, contrast, saturation, cropLeft/Right/Top/Bottom, timeRemap) OR an effect param: effect.{effectId|effectKind}.{param}. timeMs is CLIP-LOCAL ms (omit = playhead). Values: numbers in UI units; effect color params take '#hex'; effect enum/boolean params take the option value / boolean (hold-only). Optional per-side interpolation (interpolationIn/Out) and bezier handles (handleIn/handleOut as [x,y] 0-1).",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          property: z.string().min(1),
          value: ValueSchema,
          timeMs: z.number().optional(),
          interpolation: Interp.default("linear"),
          interpolationIn: Interp.optional(),
          interpolationOut: Interp.optional(),
          handleIn: z.tuple([z.number(), z.number()]).optional(),
          handleOut: z.tuple([z.number(), z.number()]).optional(),
        }),
      ),
      needsApproval: requiresApproval("set_keyframe"),
      execute: async ({ clipId, property, value, timeMs, interpolation, interpolationIn, interpolationOut, handleIn, handleOut }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const clip = r.match;

        const { track: existing, def, error } = resolveProperty(clip.id, property);
        if (error) return { ok: false, error };

        let local = timeMs;
        if (local === undefined) {
          const ph = engineStore.getState().ui?.playheadTime ?? 0;
          local = ph - clip.display.from;
          if (local < 0) return { ok: false, error: "Playhead is before the clip start — pass timeMs explicitly (ms from clip start)." };
        }
        if (local > clip.display.to - clip.display.from) {
          return { ok: false, error: `timeMs ${local} exceeds the clip duration (${clip.display.to - clip.display.from} ms).` };
        }

        // Discrete properties (boolean/enum) must hold — coerce interpolation.
        const interp = def?.discrete ? "hold" : interpolation;
        const coerced: KeyValue =
          def?.valueType === "number" && typeof value !== "number"
            ? Number(value)
            : (value as KeyValue);

        const propertyId = existing?.property ?? propertyTrackId(clip.id, property);
        const defaultValue = def?.defaultValue ?? getPropertyDefault(property);
        const applied = await dispatchEditorCommand({
          type: "EDIT_KEYFRAME", payload: {
            clipId: clip.id, property: propertyId, timeMs: local,
            defaultValue: typeof defaultValue === "number" ? defaultValue : undefined,
            patch: { value: coerced, interpolation: interp, interpolationIn, interpolationOut, handleIn, handleOut },
          },
        });
        return { ok: applied === true, verified: applied === true, clipId: clip.id,
          property: propertyId, keyframe: { time: local, value: coerced, interpolation: interp } };
      },
    }),

    update_keyframe: tool({
      description: "Change ONE existing keyframe's value, interpolation (per-side) or bezier handles without adding a new one. Identify by timeMs (nearest match).",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          property: z.string().min(1),
          timeMs: z.number(),
          value: ValueSchema.optional(),
          interpolation: Interp.optional(),
          handleIn: z.tuple([z.number(), z.number()]).optional(),
          handleOut: z.tuple([z.number(), z.number()]).optional(),
        }),
      ),
      needsApproval: requiresApproval("update_keyframe"),
      execute: async ({ clipId, property, timeMs, value, interpolation, handleIn, handleOut }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const { track: existing, error } = resolveProperty(r.match.id, property);
        if (error) return { ok: false, error };
        if (!existing) return { ok: false, error: `No keyframe track for "${property}" on this clip.` };
        const kf = existing.keyframes.reduce((best, k) =>
          best == null || Math.abs(k.time - timeMs) < Math.abs(best.time - timeMs) ? k : best, null as Keyframe | null);
        if (!kf) return { ok: false, error: "Track has no keyframes." };

        const applied = await dispatchEditorCommand({
          type: "EDIT_KEYFRAME", payload: { clipId: r.match.id, property: existing.property,
            keyframeId: kf.id, patch: { value, interpolation, handleIn, handleOut } },
        });
        return { ok: applied === true, verified: applied === true, clipId: r.match.id,
          property: existing.property, keyframe: { timeMs: kf.time, updated: { value, interpolation, handleIn, handleOut } } };
      },
    }),

    remove_keyframe: tool({
      description: "Remove one keyframe by property + time, or the whole property track when removeAll=true.",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          property: z.string().min(1),
          timeMs: z.number().optional(),
          removeAll: z.boolean().default(false),
        }),
      ),
      needsApproval: requiresApproval("remove_keyframe"),
      execute: async ({ clipId, property, timeMs, removeAll }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const { track: existing, error } = resolveProperty(r.match.id, property);
        if (error) return { ok: false, error };
        if (!existing) return { ok: false, error: `No keyframe track for "${property}" on this clip.` };
        if (removeAll) {
          const applied = await dispatchEditorCommand(removeKeyframeTrack(r.match.id, existing.property));
          return { ok: applied === true, verified: applied === true, clipId: r.match.id, property: existing.property, removed: "track" };
        }
        if (timeMs === undefined) return { ok: false, error: "Pass timeMs (ms from clip start) or removeAll=true." };
        const kf = existing.keyframes.reduce((best, k) =>
          best == null || Math.abs(k.time - timeMs) < Math.abs(best.time - timeMs) ? k : best, null as Keyframe | null);
        if (!kf) return { ok: false, error: "No keyframes on this track." };
        const applied = await dispatchEditorCommand({ type: "KEYFRAME_REMOVE", payload: {
          clipId: r.match.id, property: existing.property, keyframeId: kf.id,
        } });
        return { ok: applied === true, verified: applied === true, clipId: r.match.id, property: existing.property, removedAt: kf.time };
      },
    }),

    get_keyframes: tool({
      description: "Inspect a clip's keyframe tracks: every animated property (built-in or effect param) with its keyframes (time, value, interpolation, handles).",
      inputSchema: zodSchema(
        z.object({ clipId: z.string().optional(), property: z.string().optional() }),
      ),
      needsApproval: requiresApproval("get_keyframes"),
      execute: async ({ clipId, property }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const all: Record<string, KeyframeTrack> = engineStore.getState().keyframesByClip?.[r.match.id] ?? {};
        const entries = Object.entries(all).filter(([p]) => !property || p === property || p.endsWith(`.${property}`));
        const properties = entries.map(([p, track]) => ({
          property: p,
          defaultValue: track.defaultValue,
          keyframes: track.keyframes.map((k) => ({
            timeMs: k.time,
            value: k.value,
            interpolation: k.interpolation,
            ...(k.handles ? { handles: k.handles } : {}),
            ...(k.inHandle ? { inHandle: k.inHandle } : {}),
            ...(k.outHandle ? { outHandle: k.outHandle } : {}),
          })),
        }));
        return { ok: true, clipId: r.match.id, propertyCount: properties.length, properties };
      },
    }),

    copy_keyframes: tool({
      description: "Copy a property's keyframe track (from a clip) to the agent's keyframe clipboard.",
      inputSchema: zodSchema(
        z.object({ clipId: z.string().optional(), property: z.string().min(1) }),
      ),
      needsApproval: requiresApproval("copy_keyframes"),
      execute: async ({ clipId, property }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const { track: existing, error } = resolveProperty(r.match.id, property);
        if (error) return { ok: false, error };
        if (!existing || !existing.keyframes.length) return { ok: false, error: `No keyframes on "${property}".` };
        keyframeClipboard = { source: structuredClone(existing), fromClip: r.match.id, property: existing.property };
        return { ok: true, verified: true, copied: existing.keyframes.length, property: existing.property };
      },
    }),

    paste_keyframes: tool({
      description:
        "Paste previously copied keyframes onto a clip + property. offsetMs shifts times (default 0).",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          property: z.string().min(1),
          offsetMs: z.number().default(0),
        }),
      ),
      needsApproval: requiresApproval("paste_keyframes"),
      execute: async ({ clipId, property, offsetMs }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        if (!keyframeClipboard) return { ok: false, error: "Keyframe clipboard empty — copy_keyframes first." };
        const { def, error } = resolveProperty(r.match.id, property);
        if (error) return { ok: false, error };
        const targetProp = propertyTrackId(r.match.id, property);
        const applied = await dispatchEditorCommand({
          type: "PASTE_KEYFRAME_TRACK", payload: { clipId: r.match.id, property: targetProp,
            source: keyframeClipboard.source, offsetMs: Math.max(0, offsetMs) },
        });
        return { ok: applied === true, verified: applied === true, clipId: r.match.id,
          property: targetProp, pasted: keyframeClipboard.source.keyframes.length };
      },
    }),

    clear_clip_keyframes: tool({
      description: "Remove ALL keyframe tracks from a clip (returns it to static property values).",
      inputSchema: zodSchema(z.object({ clipId: z.string().optional() })),
      needsApproval: requiresApproval("clear_clip_keyframes"),
      execute: async ({ clipId }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const before = Object.keys(engineStore.getState().keyframesByClip?.[r.match.id] ?? {}).length;
        const applied = await dispatchEditorCommand(clearKeyframesForClip(r.match.id));
        return { ok: applied === true, verified: applied === true, clipId: r.match.id, removedTracks: applied ? before : 0 };
      },
    }),

    list_keyframable_properties: tool({
      description:
        "List everything that can be keyframed: built-in clip properties (with ranges/defaults) AND the parameters of the effects applied to a clip (pass clipId). Effect params use effect.{effectId|kind}.{param} paths.",
      inputSchema: zodSchema(z.object({ clipId: z.string().optional() })),
      needsApproval: requiresApproval("list_keyframable_properties"),
      execute: async ({ clipId }) => {
        const builtins = BUILTIN_PROPERTIES.map((d) => ({
          id: d.id,
          label: d.label,
          valueType: d.valueType,
          min: d.min,
          max: d.max,
          default: d.defaultValue,
          unit: d.unit ?? undefined,
        }));
        let effectParams: Array<{ id: string; effect: string; param: string; valueType: string; discrete?: boolean; min?: number; max?: number }> = [];
        if (clipId) {
          const r = resolveClipStrict(clipId);
          if (r.status === "ambiguous") return resolutionError(r, "clips");
          if (r.match) {
            effectParams = r.match.appliedEffects.flatMap((e) => {
              const controls = getEffectDef(e.kind)?.controls ?? (getAudioEffectDef(e.kind)?.controls as never);
              return (controls ?? []).map((c: any) => ({
                id: `effect.${e.id}.${c.key}`,
                effect: `${e.kind} (${e.id})`,
                param: c.key,
                valueType: c.type === "range" ? "number" : c.type,
                discrete: c.type === "toggle" || c.type === "select",
                ...(typeof c.min === "number" ? { min: c.min } : {}),
                ...(typeof c.max === "number" ? { max: c.max } : {}),
              }));
            });
          }
        }
        return {
          ok: true,
          builtinCount: builtins.length,
          properties: builtins,
          ...(clipId ? { effectParams, effectParamCount: effectParams.length } : {}),
          note: clipId
            ? "Effect params animate via set_keyframe with property=effect.{effectId}.{param}."
            : "Pass clipId to also list the keyframable parameters of that clip's applied effects (incl. timeRemap for speed ramps).",
        };
      },
    }),
  };
}

let keyframeClipboard: { source: KeyframeTrack; fromClip: string; property: string } | null = null;
