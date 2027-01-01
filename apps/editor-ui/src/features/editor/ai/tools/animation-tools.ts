import { updateDetails } from "@/features/editor/engine";
import { ANIMATIONS } from "@/features/editor/panels/animation-gallery-panel";
/**
 * Text & caption animation tools — exposes the animation gallery system
 * (animations.in/out/loop, perWordStaggerMs, animDurationMs, impactIntensity,
 * motionVariability, animatedWordIndices) that was previously UI-only.
 */
import { tool, zodSchema } from "ai";
import { z } from "zod";
import { requiresApproval } from "./approval-policy";
import { resolutionError, resolveClipStrict } from "./resolve";
import { dispatchEditorCommand } from "@/features/editor/ai/runtime/scoped-dispatch";

export const ANIM_KEYS = ANIMATIONS.map((a) => a.key);

export function buildAnimationTools() {
	return {
		apply_text_animation: tool({
			description:
				"Apply an in/entrance (or looping) word animation to a TEXT or CAPTION clip — the same system as the animation gallery. animation: slideUp/slideDown/slideLeft/slideRight/popUp/popDown/zoomIn/zoomOut/typewriter/spin/flip/rotation. durationMs + staggerMs tune timing (stagger = delay between words).",
			inputSchema: zodSchema(
				z.object({
					clipId: z.string().optional(),
					animation: z.enum(ANIM_KEYS as [string, ...string[]]),
					durationMs: z.number().min(50).max(5000).optional(),
					staggerMs: z.number().min(0).max(2000).optional(),
				}),
			),
			needsApproval: requiresApproval("apply_text_animation"),
			execute: async ({ clipId, animation, durationMs, staggerMs }) => {
				const r = resolveClipStrict(clipId);
				if (r.status === "ambiguous") return resolutionError(r, "clips");
				if (!r.match)
					return {
						ok: false,
						error: "Clip not found. Animations apply to text/caption clips.",
					};
				const type = (r.match.type ?? "").toLowerCase();
				if (type !== "text" && type !== "caption") {
					return {
						ok: false,
						error: `Clip type "${r.match.type}" doesn't support word animations — target a text or caption clip.`,
					};
				}
				const item = ANIMATIONS.find((a) => a.key === animation);
				const animations = item?.loop
					? { in: null, out: null, loop: { name: animation } }
					: {
							in: { name: animation, direction: item?.direction ?? "normal" },
							out: null,
							loop: null,
						};
				const applied = await dispatchEditorCommand(
					updateDetails(r.match.id, {
						animations,
						perWordStaggerMs: staggerMs ?? item?.defaultStaggerMs ?? 40,
						animDurationMs: durationMs ?? item?.defaultDurationMs ?? 250,
					}),
				);
				return {
					ok: applied === true,
					verified: applied === true,
					clipId: r.match.id,
					animation,
					loop: Boolean(item?.loop),
					durationMs: durationMs ?? item?.defaultDurationMs ?? 250,
					staggerMs: staggerMs ?? item?.defaultStaggerMs ?? 40,
				};
			},
		}),

		set_text_animation_tuning: tool({
			description:
				"Fine-tune a caption/text animation's feel: impactIntensity (punch of per-word pops, 0-100), motionVariability (organic randomness, 0-100), and animatedWordIndices (only animate specific words, 0-based).",
			inputSchema: zodSchema(
				z.object({
					clipId: z.string().optional(),
					impactIntensity: z.number().min(0).max(100).optional(),
					motionVariability: z.number().min(0).max(100).optional(),
					animatedWordIndices: z.array(z.number().int().min(0)).optional(),
				}),
			),
			needsApproval: requiresApproval("set_text_animation_tuning"),
			execute: async ({
				clipId,
				impactIntensity,
				motionVariability,
				animatedWordIndices,
			}) => {
				const r = resolveClipStrict(clipId);
				if (r.status === "ambiguous") return resolutionError(r, "clips");
				if (!r.match) return { ok: false, error: "Clip not found." };
				const patch: Record<string, unknown> = {};
				if (impactIntensity !== undefined)
					patch.impactIntensity = impactIntensity;
				if (motionVariability !== undefined)
					patch.motionVariability = motionVariability;
				if (animatedWordIndices !== undefined)
					patch.animatedWordIndices = animatedWordIndices;
				if (!Object.keys(patch).length)
					return { ok: false, error: "Nothing to change." };
				const applied = await dispatchEditorCommand(updateDetails(r.match.id, patch));
				return {
					ok: applied === true,
					verified: applied === true,
					clipId: r.match.id,
					updated: Object.keys(patch),
				};
			},
		}),

		clear_text_animation: tool({
			description:
				"Remove the animation from a text/caption clip (keeps content and styling).",
			inputSchema: zodSchema(z.object({ clipId: z.string().optional() })),
			needsApproval: requiresApproval("clear_text_animation"),
			execute: async ({ clipId }) => {
				const r = resolveClipStrict(clipId);
				if (r.status === "ambiguous") return resolutionError(r, "clips");
				if (!r.match) return { ok: false, error: "Clip not found." };
				const applied = await dispatchEditorCommand(
					updateDetails(r.match.id, {
						animations: { in: null, out: null, loop: null },
					}),
				);
				return {
					ok: applied === true,
					verified: applied === true,
					clipId: r.match.id,
				};
			},
		}),

		list_text_animations: tool({
			description:
				"List the available text/caption animations with their categories and default timings.",
			inputSchema: zodSchema(z.object({})),
			needsApproval: requiresApproval("list_text_animations"),
			execute: async () => ({
				ok: true,
				animations: ANIMATIONS.map((a) => ({
					key: a.key,
					label: a.label,
					category: a.category,
					loop: Boolean(a.loop),
					defaultDurationMs: a.defaultDurationMs,
					defaultStaggerMs: a.defaultStaggerMs,
				})),
			}),
		}),
	};
}
