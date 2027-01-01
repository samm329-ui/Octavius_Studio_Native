/**
 * Lumetri color tools — deep edition.
 * Fixed: colorWheels → colorWheelsAndMatch (the real engine key).
 * Added: curves (RGB + hue/sat point arrays), HSL secondary, vignette,
 * input LUT, per-module reset, and full-module params in one apply call.
 */
import { tool, zodSchema } from "ai";
import { z } from "zod";
import {
  engineStore,
  applyEffect,
  updateEffectParams,
  removeEffect,
  toggleEffect,
  resetLumetriEffect,
  resetLumetriModuleCommand,
  type LumetriColorParams,
} from "@/features/editor/engine";
import { resolveClipStrict, resolutionError } from "./resolve";
import { requiresApproval } from "./approval-policy";
import { dispatchEditorCommand } from "@/features/editor/ai/runtime/scoped-dispatch";

const LUMETRI_KIND = "ocx-color-grade";

function findLumetriEffect(clipId: string) {
  const clip = engineStore.getState().clips[clipId];
  return clip?.appliedEffects.find((e) => e.kind === LUMETRI_KIND || e.kind === "cc-lumetri");
}

async function upsertLumetri(clipId: string, params: Record<string, unknown>) {
  const existing = findLumetriEffect(clipId);
  const command = existing
    ? updateEffectParams(clipId, existing.id, params)
    : applyEffect(clipId, LUMETRI_KIND, params);
  const effectId = existing?.id ?? (command.type === "APPLY_EFFECT" ? command.payload.effect.id : undefined);
  const applied = await dispatchEditorCommand(command);
  return { applied: applied === true, effectId: applied === true ? effectId : undefined };
}

const CurvePoint = z.object({ x: z.number().min(0).max(255), y: z.number().min(0).max(255) });

export function buildLumetriTools() {
  return {
    apply_color_grading: tool({
      description:
        "Apply Lumetri color grading to a clip (the same grading the Color workspace uses). Modules (pass any): basicCorrection {temperature, tint, exposure, contrast, highlights, shadows, whites, blacks}, creative {look, intensity, fadedFilm, sharpen, vibrance}, colorWheelsAndMatch {midtones/shadows/highlights: {r,g,b}, amounts}, curves {rgbCurves: {master/red/green/blue: {points: [{x,y}] }}, hueSatCurves...}, hslSecondary {selector ranges + correction}, vignette {amount, midpoint, roundness, feather, invert}, inputLUT (LUT name). Omitted values use neutral defaults.",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          params: z
            .object({
              basicCorrection: z.record(z.any()).optional(),
              creative: z.record(z.any()).optional(),
              colorWheelsAndMatch: z.record(z.any()).optional(),
              curves: z.record(z.any()).optional(),
              hslSecondary: z.record(z.any()).optional(),
              vignette: z.record(z.any()).optional(),
              inputLUT: z.string().optional(),
            })
            .optional(),
        }),
      ),
      needsApproval: requiresApproval("apply_color_grading"),
      execute: async ({ clipId, params }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const result = await upsertLumetri(r.match.id, params ?? {});
        return { ok: result.applied, verified: result.applied, clipId: r.match.id, effectId: result.effectId };
      },
    }),

    update_color_grading: tool({
      description:
        "Change one path in an existing Lumetri grade. path is dotted into the grading model: 'basicCorrection.exposure', 'creative.vibrance', 'colorWheelsAndMatch.midtones.red', 'vignette.amount', 'curves.rgbCurves.master.points' (pass points array as value), 'hslSecondary.selector.hueRange' ({min,max}).",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          path: z.string().min(1),
          value: z.any(),
        }),
      ),
      needsApproval: requiresApproval("update_color_grading"),
      execute: async ({ clipId, path, value }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const existing = findLumetriEffect(r.match.id);
        if (!existing) {
          return { ok: false, error: "No color grading on this clip yet — call apply_color_grading first." };
        }
        // Guard: reject the historical dead key so the model never writes into it.
        if (path.startsWith("colorWheels.") || path.includes(".colorWheels.")) {
          return { ok: false, error: `Key "colorWheels" does not exist — the engine key is "colorWheelsAndMatch". Use e.g. 'colorWheelsAndMatch.midtones.red'.` };
        }
        const keys = path.split(".");
        const nested: Record<string, unknown> = {};
        let current: Record<string, unknown> = nested;
        for (let i = 0; i < keys.length - 1; i++) {
          current[keys[i]] = {};
          current = current[keys[i]] as Record<string, unknown>;
        }
        current[keys[keys.length - 1]] = value;
        const applied = await dispatchEditorCommand(updateEffectParams(r.match.id, existing.id, nested));
        return { ok: applied === true, verified: applied === true, clipId: r.match.id, effectId: existing.id, path };
      },
    }),

    set_rgb_curve: tool({
      description:
        "Set an RGB curve channel from control points (x,y in 0-255; x = input luminance, y = output). channel: master/red/green/blue. Pass points sorted by x. Example: gentle S-curve [{x:0,y:0},{x:64,y:56},{x:192,y:200},{x:255,y:255}].",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          channel: z.enum(["master", "red", "green", "blue"]),
          points: z.array(CurvePoint).min(2),
          enabled: z.boolean().default(true),
        }),
      ),
      needsApproval: requiresApproval("set_rgb_curve"),
      execute: async ({ clipId, channel, points, enabled }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const sorted = [...points].sort((a, b) => a.x - b.x);
        const result = await upsertLumetri(r.match.id, {
            curves: { enabled, rgbCurves: { [channel]: { enabled: true, points: sorted } } },
          });
        return { ok: result.applied, verified: result.applied, clipId: r.match.id, channel, points: sorted };
      },
    }),

    set_hue_sat_curve: tool({
      description:
        "Set a hue/sat curve. curve: hueVsSat (shift saturation at a hue), hueVsHue (shift hue), hueVsLuma, lumaVsSat, satVsSat. Points: x = hue (0-255 scale) or luma/sat depending on curve, y = adjustment.",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          curve: z.enum(["hueVsSat", "hueVsHue", "hueVsLuma", "lumaVsSat", "satVsSat"]),
          points: z.array(CurvePoint).min(2),
          enabled: z.boolean().default(true),
        }),
      ),
      needsApproval: requiresApproval("set_hue_sat_curve"),
      execute: async ({ clipId, curve, points, enabled }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const sorted = [...points].sort((a, b) => a.x - b.x);
        const result = await upsertLumetri(r.match.id, {
            curves: { hueSatCurves: { [curve]: { enabled: true, points: sorted } } },
          });
        return { ok: result.applied, verified: result.applied, clipId: r.match.id, curve, points: sorted };
      },
    }),

    set_hsl_secondary: tool({
      description:
        "Apply an HSL Secondary correction: select a color range (hue/saturation/luma ranges, 0-1) then correct it (color {r,g,b} -100..100, temperature, tint, contrast, sharpen, saturation). This is the 'isolate and grade one color' tool (e.g. teal sky, red dress).",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          hueRange: z.object({ min: z.number().min(0).max(1), max: z.number().min(0).max(1) }),
          saturationRange: z.object({ min: z.number().min(0).max(1), max: z.number().min(0).max(1) }).optional(),
          lumaRange: z.object({ min: z.number().min(0).max(1), max: z.number().min(0).max(1) }).optional(),
          denoise: z.number().min(0).max(100).optional(),
          blur: z.number().min(0).max(100).optional(),
          correction: z
            .object({
              color: z.object({ r: z.number().min(-100).max(100), g: z.number().min(-100).max(100), b: z.number().min(-100).max(100) }).optional(),
              temperature: z.number().min(-100).max(100).optional(),
              tint: z.number().min(-100).max(100).optional(),
              contrast: z.number().min(-100).max(100).optional(),
              sharpen: z.number().min(-100).max(100).optional(),
              saturation: z.number().min(-100).max(100).optional(),
            })
            .optional(),
        }),
      ),
      needsApproval: requiresApproval("set_hsl_secondary"),
      execute: async ({ clipId, hueRange, saturationRange, lumaRange, denoise, blur, correction }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const patch: Record<string, unknown> = {
          hslSecondary: {
            enabled: true,
            key: { setColor: null, addColors: [], removeColors: [] },
            selector: {
              hueRange,
              saturationRange: saturationRange ?? { min: 0, max: 1 },
              lumaRange: lumaRange ?? { min: 0, max: 1 },
            },
            refine: { denoise: denoise ?? 0, blur: blur ?? 0 },
            correction: { enabled: true, ...(correction ?? {}) },
          },
        };
        const result = await upsertLumetri(r.match.id, patch);
        return { ok: result.applied, verified: result.applied, clipId: r.match.id, selector: { hueRange, saturationRange, lumaRange } };
      },
    }),

    set_vignette: tool({
      description:
        "Apply a vignette to a clip: amount (-100 lighten to 100 darken), midpoint, roundness, feather, invert. amount 0 removes the effect visually.",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          amount: z.number().min(-100).max(100),
          midpoint: z.number().min(0).max(100).default(50),
          roundness: z.number().min(-100).max(100).default(0),
          feather: z.number().min(0).max(100).default(50),
          invert: z.boolean().default(false),
        }),
      ),
      needsApproval: requiresApproval("set_vignette"),
      execute: async ({ clipId, amount, midpoint, roundness, feather, invert }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const result = await upsertLumetri(r.match.id, {
            vignette: { enabled: amount !== 0, amount, midpoint, roundness, feather, invert },
          });
        return { ok: result.applied, verified: result.applied, clipId: r.match.id, vignette: { amount, midpoint, roundness, feather, invert } };
      },
    }),

    reset_color_grading_module: tool({
      description: "Reset ONE Lumetri module to neutral: basicCorrection, creative, colorWheelsAndMatch, curves, hslSecondary, or vignette. Keeps the rest of the grade.",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          module: z.enum(["basicCorrection", "creative", "colorWheelsAndMatch", "curves", "hslSecondary", "vignette", "mask"]),
        }),
      ),
      needsApproval: requiresApproval("reset_color_grading_module"),
      execute: async ({ clipId, module }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const existing = findLumetriEffect(r.match.id);
        if (!existing) return { ok: false, error: "No color grading on this clip." };
        const applied = await dispatchEditorCommand(resetLumetriModuleCommand(r.match.id, existing.id, module as keyof LumetriColorParams));
        return { ok: applied === true, verified: applied === true, clipId: r.match.id, module };
      },
    }),

    reset_color_grading: tool({
      description: "Reset a clip's ENTIRE Lumetri grade to neutral defaults (keeps the effect applied).",
      inputSchema: zodSchema(z.object({ clipId: z.string().optional() })),
      needsApproval: requiresApproval("reset_color_grading"),
      execute: async ({ clipId }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const existing = findLumetriEffect(r.match.id);
        if (!existing) return { ok: false, error: "No color grading on this clip." };
        const applied = await dispatchEditorCommand(resetLumetriEffect(r.match.id, existing.id));
        return { ok: applied === true, verified: applied === true, clipId: r.match.id, effectId: existing.id };
      },
    }),

    toggle_color_grading: tool({
      description: "Bypass or re-enable a clip's Lumetri grade without deleting it.",
      inputSchema: zodSchema(
        z.object({ clipId: z.string().optional(), enabled: z.boolean() }),
      ),
      needsApproval: requiresApproval("toggle_color_grading"),
      execute: async ({ clipId, enabled }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const existing = findLumetriEffect(r.match.id);
        if (!existing) return { ok: false, error: "No color grading on this clip." };
        const applied = await dispatchEditorCommand(toggleEffect(r.match.id, existing.id, enabled));
        return { ok: applied === true, verified: applied === true, clipId: r.match.id, effectId: existing.id, enabled };
      },
    }),

    remove_color_grading: tool({
      description: "Remove the Lumetri grade from a clip entirely. Destructive.",
      inputSchema: zodSchema(z.object({ clipId: z.string().optional() })),
      needsApproval: requiresApproval("remove_color_grading"),
      execute: async ({ clipId }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const existing = findLumetriEffect(r.match.id);
        if (!existing) return { ok: false, error: "No color grading on this clip." };
        const applied = await dispatchEditorCommand(removeEffect(r.match.id, existing.id));
        return { ok: applied === true, verified: applied === true, clipId: r.match.id };
      },
    }),

    get_color_grading: tool({
      description: "Read a clip's current Lumetri grading parameters (all modules).",
      inputSchema: zodSchema(z.object({ clipId: z.string().optional() })),
      needsApproval: requiresApproval("get_color_grading"),
      execute: async ({ clipId }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const existing = findLumetriEffect(r.match.id);
        if (!existing) return { ok: true, clipId: r.match.id, graded: false, params: null };
        return { ok: true, clipId: r.match.id, graded: true, enabled: existing.enabled !== false, effectId: existing.id, params: existing.params };
      },
    }),
  };
}
