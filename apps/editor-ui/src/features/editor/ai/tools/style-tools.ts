import { dispatchAndReadNativeProject } from "@/features/editor/ai/runtime/scoped-dispatch";
import {
	engineStore,
	setGlobalGrading,
	toggleEffect,
	updateDetails,
} from "@/features/editor/engine";
/**
 * Style tools — clip-level compositing style + project-wide grading:
 *  - set_blend_mode: the 27-mode Premiere-style blend system
 *    (details.blendMode, consumed by the export snapshot and the native renderer)
 *  - set_global_grading / get_global_grading: project-wide grade (SET_GLOBAL_GRADING)
 *  - toggle_effect: generic effect enable/disable (works for ANY applied effect,
 *    not just Lumetri)
 */
import { tool, zodSchema } from "ai";
import { z } from "zod";
import { requiresApproval } from "./approval-policy";
import { resolutionError, resolveClipStrict } from "./resolve";
import { dispatchEditorCommand } from "@/features/editor/ai/runtime/scoped-dispatch";

export const BLEND_MODES = [
	"normal",
	"dissolve",
	"darken",
	"multiply",
	"color-burn",
	"linear-burn",
	"darker-color",
	"lighten",
	"screen",
	"color-dodge",
	"linear-dodge",
	"lighter-color",
	"overlay",
	"soft-light",
	"hard-light",
	"vivid-light",
	"linear-light",
	"pin-light",
	"hard-mix",
	"difference",
	"exclusion",
	"subtract",
	"divide",
	"hue",
	"saturation",
	"color",
	"luminosity",
] as const;

export function buildStyleTools() {
	return {
		set_blend_mode: tool({
			description:
				"Set a clip's blend (compositing) mode — how it mixes with layers beneath. Common: multiply (darken/contrast), screen (glow/lighten), overlay (punch contrast), difference/exclusion (invert effect), luminosity (light only). Pass 'normal' to reset.",
			inputSchema: zodSchema(
				z.object({
					clipId: z.string().optional(),
					mode: z.enum(BLEND_MODES),
				}),
			),
			needsApproval: requiresApproval("set_blend_mode"),
			execute: async ({ clipId, mode }) => {
				const r = resolveClipStrict(clipId);
				if (r.status === "ambiguous") return resolutionError(r, "clips");
				if (!r.match) return { ok: false, error: "Clip not found." };
				const project = await dispatchAndReadNativeProject(updateDetails(r.match.id, { blendMode: mode }));
				if (!project) return { ok: false, error: "Native blend edit could not be confirmed." };
				const after = (project.clips[r.match.id]?.details as any)
					?.blendMode;
				return {
					ok: true,
					verified: after === mode,
					clipId: r.match.id,
					blendMode: mode,
				};
			},
		}),

		get_blend_mode: tool({
			description: "Read a clip's current blend mode.",
			inputSchema: zodSchema(z.object({ clipId: z.string().optional() })),
			needsApproval: requiresApproval("get_blend_mode"),
			execute: async ({ clipId }) => {
				const r = resolveClipStrict(clipId);
				if (r.status === "ambiguous") return resolutionError(r, "clips");
				if (!r.match) return { ok: false, error: "Clip not found." };
				const mode = (r.match.details as any)?.blendMode ?? "normal";
				return {
					ok: true,
					clipId: r.match.id,
					blendMode: mode,
					available: BLEND_MODES,
				};
			},
		}),

		set_global_grading: tool({
			description:
				"Apply a PROJECT-WIDE color grade that sits on top of every clip (the Color workspace's global grading layer). Pass params (same Lumetri module structure as apply_color_grading) and enabled (default true). Per-clip grades still apply underneath.",
			inputSchema: zodSchema(
				z.object({
					enabled: z.boolean().default(true),
					params: z.record(z.any()).optional(),
				}),
			),
			needsApproval: requiresApproval("set_global_grading"),
			execute: async ({ enabled, params }) => {
				const applied = await dispatchEditorCommand(
					setGlobalGrading({ enabled, params: params ?? {} }),
				);
				return {
					ok: applied === true,
					verified: applied === true,
					globalGrading: applied ? { enabled, params: params ?? {} } : null,
				};
			},
		}),

		get_global_grading: tool({
			description:
				"Read the project-wide global grading layer (enabled + params).",
			inputSchema: zodSchema(z.object({})),
			needsApproval: requiresApproval("get_global_grading"),
			execute: async () => {
				const state = engineStore.getState() as any;
				return { ok: true, globalGrading: state.globalGrading ?? null };
			},
		}),

		toggle_effect: tool({
			description:
				"Enable or disable ANY applied effect on a clip without removing it (works for video effects, audio effects, and the Lumetri grade). Identify the effect by effectId or kind.",
			inputSchema: zodSchema(
				z.object({
					clipId: z.string().optional(),
					effectId: z.string().optional(),
					kind: z.string().optional(),
					enabled: z.boolean(),
				}),
			),
			needsApproval: requiresApproval("toggle_effect"),
			execute: async ({ clipId, effectId, kind, enabled }) => {
				const r = resolveClipStrict(clipId);
				if (r.status === "ambiguous") return resolutionError(r, "clips");
				if (!r.match) return { ok: false, error: "Clip not found." };
				const target = effectId
					? r.match.appliedEffects.find((e) => e.id === effectId)
					: kind
						? r.match.appliedEffects.find((e) => e.kind === kind)
						: undefined;
				if (!target) {
					return {
						ok: false,
						error: `Effect not found. Applied effects: ${r.match.appliedEffects.map((e) => `${e.kind}(${e.id})`).join(", ") || "none"}`,
					};
				}
				const project = await dispatchAndReadNativeProject(toggleEffect(r.match.id, target.id, enabled));
				if (!project) return { ok: false, error: "Native effect edit could not be confirmed." };
				const after = project.clips[r.match.id]?.appliedEffects.find((e) => e.id === target.id);
				return {
					ok: true,
					verified: Boolean(after && after.enabled === enabled),
					clipId: r.match.id,
					effectId: target.id,
					kind: target.kind,
					enabled,
				};
			},
		}),
	};
}
