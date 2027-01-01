import { engineStore, nanoid, updateDetails } from "@/features/editor/engine";
import type {
	ClipMasks,
	Mask,
	MaskShape,
} from "@/features/editor/engine/engine-core";
/**
 * Mask tools — the editor's opacity-mask system (clip.details.masks).
 * Masks isolate effects/adjustments to a shape region; per-mask feather,
 * opacity, expansion and inversion are supported. (Rotoscoping/AI matte is
 * explicitly OUT of scope for the agent.)
 *
 * Geometry coordinates are normalized 0-100 (percent of frame), matching the
 * MaskEditor's canvas mapping (preview-drawing-overlay.tsx).
 */
import { tool, zodSchema } from "ai";
import { z } from "zod";
import { requiresApproval } from "./approval-policy";
import { resolutionError, resolveClipStrict } from "./resolve";
import { dispatchEditorCommand } from "@/features/editor/ai/runtime/scoped-dispatch";

function getMasks(clipId: string): ClipMasks {
	const clip = engineStore.getState().clips[clipId];
	const cm = (clip?.details as any)?.masks as ClipMasks | undefined;
	return cm && Array.isArray(cm.masks)
		? { masks: cm.masks, activeMaskId: cm.activeMaskId ?? null }
		: { masks: [], activeMaskId: null };
}

function commitMasks(clipId: string, cm: ClipMasks) {
	return dispatchEditorCommand(updateDetails(clipId, { masks: cm }));
}

/** Build a full Mask from normalized shape params (percent of frame). */
function buildMask(shape: MaskShape, p: Record<string, unknown>): Mask {
	const id = nanoid();
	const base = {
		id,
		name: (p.name as string) || `${shape} mask`,
		enabled: true,
		type: (shape === "rect" ? "rectangle" : "oval") as Mask["type"],
		shape,
		points: [],
		closed: true,
		feather: (p.feather as number) ?? 0,
		opacity: (p.opacity as number) ?? 100,
		expansion: (p.expansion as number) ?? 0,
		inverted: (p.inverted as boolean) ?? false,
	};
	if (shape === "rect") {
		return {
			...base,
			centerX: 50,
			centerY: 50,
			radiusX: 25,
			radiusY: 25,
			x: (p.x as number) ?? 10,
			y: (p.y as number) ?? 10,
			width: (p.width as number) ?? 80,
			height: (p.height as number) ?? 80,
			cornerRadius: (p.cornerRadius as number) ?? 0,
		};
	}
	return {
		...base,
		x: 0,
		y: 0,
		width: 0,
		height: 0,
		cornerRadius: 0,
		centerX: (p.centerX as number) ?? 50,
		centerY: (p.centerY as number) ?? 50,
		radiusX: (p.radiusX as number) ?? 25,
		radiusY: (p.radiusY as number) ?? 25,
	};
}

export function buildMaskTools() {
	return {
		add_mask: tool({
			description:
				"Add a shape mask to a clip (isolate effects/opacity to a region). Shapes: ellipse (centerX/centerY/radiusX/radiusY) or rect (x/y/width/height) — all percentages of the frame (0-100). Optional feather, opacity, expansion, inverted, name.",
			inputSchema: zodSchema(
				z.object({
					clipId: z.string().optional(),
					shape: z.enum(["ellipse", "rect"]),
					name: z.string().optional(),
					centerX: z.number().min(0).max(100).optional(),
					centerY: z.number().min(0).max(100).optional(),
					radiusX: z.number().min(0).max(100).optional(),
					radiusY: z.number().min(0).max(100).optional(),
					x: z.number().min(0).max(100).optional(),
					y: z.number().min(0).max(100).optional(),
					width: z.number().min(0).max(100).optional(),
					height: z.number().min(0).max(100).optional(),
					cornerRadius: z.number().min(0).max(100).optional(),
					feather: z.number().min(0).max(100).optional(),
					opacity: z.number().min(0).max(100).optional(),
					expansion: z.number().min(-100).max(100).optional(),
					inverted: z.boolean().optional(),
				}),
			),
			needsApproval: requiresApproval("add_mask"),
			execute: async (args) => {
				const r = resolveClipStrict(args.clipId);
				if (r.status === "ambiguous") return resolutionError(r, "clips");
				if (!r.match) return { ok: false, error: "Clip not found." };
				const cm = getMasks(r.match.id);
				const mask = buildMask(args.shape, args);
				const next: ClipMasks = {
					masks: [...cm.masks, mask],
					activeMaskId: mask.id,
				};
				const applied = await commitMasks(r.match.id, next);
				return {
					ok: applied === true,
					verified: applied === true,
					clipId: r.match.id,
					maskId: mask.id,
					maskCount: applied ? next.masks.length : cm.masks.length,
					note: "Geometry is in frame percent (0-100). Feather blurs edges; inverted=true affects everything OUTSIDE the shape.",
				};
			},
		}),

		update_mask: tool({
			description:
				"Update an existing mask's geometry or properties: position/size fields, feather, opacity, expansion, inverted, enabled, name. Geometry in frame percent.",
			inputSchema: zodSchema(
				z.object({
					clipId: z.string().optional(),
					maskId: z.string().optional(),
					name: z.string().optional(),
					centerX: z.number().min(0).max(100).optional(),
					centerY: z.number().min(0).max(100).optional(),
					radiusX: z.number().min(0).max(100).optional(),
					radiusY: z.number().min(0).max(100).optional(),
					x: z.number().min(0).max(100).optional(),
					y: z.number().min(0).max(100).optional(),
					width: z.number().min(0).max(100).optional(),
					height: z.number().min(0).max(100).optional(),
					cornerRadius: z.number().min(0).max(100).optional(),
					feather: z.number().min(0).max(100).optional(),
					opacity: z.number().min(0).max(100).optional(),
					expansion: z.number().min(-100).max(100).optional(),
					inverted: z.boolean().optional(),
					enabled: z.boolean().optional(),
				}),
			),
			needsApproval: requiresApproval("update_mask"),
			execute: async (args) => {
				const r = resolveClipStrict(args.clipId);
				if (r.status === "ambiguous") return resolutionError(r, "clips");
				if (!r.match) return { ok: false, error: "Clip not found." };
				const cm = getMasks(r.match.id);
				if (!cm.masks.length)
					return {
						ok: false,
						error: "This clip has no masks — add_mask first.",
					};
				const mask = args.maskId
					? (cm.masks.find((m) => m.id === args.maskId) ??
						cm.masks.find(
							(m) => m.name.toLowerCase() === args.maskId?.toLowerCase(),
						))
					: (cm.masks.find((m) => m.id === cm.activeMaskId) ??
						cm.masks[cm.masks.length - 1]);
				if (!mask)
					return {
						ok: false,
						error: `Mask "${args.maskId}" not found. Masks on clip: ${cm.masks.map((m) => `${m.name} (${m.id})`).join(", ")}`,
					};

				const patch: Record<string, unknown> = {};
				for (const key of [
					"name",
					"centerX",
					"centerY",
					"radiusX",
					"radiusY",
					"x",
					"y",
					"width",
					"height",
					"cornerRadius",
					"feather",
					"opacity",
					"expansion",
					"inverted",
					"enabled",
				] as const) {
					if (args[key] !== undefined) patch[key] = args[key];
				}
				const next = { ...cm, masks: cm.masks.map(m => m.id === mask.id ? { ...m, ...patch } : m) };
				const applied = await commitMasks(r.match.id, next);
				return {
					ok: applied === true,
					verified: applied === true,
					clipId: r.match.id,
					maskId: mask.id,
					updated: Object.keys(patch),
				};
			},
		}),

		remove_mask: tool({
			description:
				"Remove a mask from a clip by maskId (or the most recently touched mask when omitted).",
			inputSchema: zodSchema(
				z.object({
					clipId: z.string().optional(),
					maskId: z.string().optional(),
				}),
			),
			needsApproval: requiresApproval("remove_mask"),
			execute: async ({ clipId, maskId }) => {
				const r = resolveClipStrict(clipId);
				if (r.status === "ambiguous") return resolutionError(r, "clips");
				if (!r.match) return { ok: false, error: "Clip not found." };
				const cm = getMasks(r.match.id);
				if (!cm.masks.length)
					return { ok: false, error: "This clip has no masks." };
				const target = maskId
					? (cm.masks.find((m) => m.id === maskId) ??
						cm.masks.find((m) => m.name.toLowerCase() === maskId.toLowerCase()))
					: (cm.masks.find((m) => m.id === cm.activeMaskId) ??
						cm.masks[cm.masks.length - 1]);
				if (!target) return { ok: false, error: `Mask "${maskId}" not found.` };
				const next: ClipMasks = {
					masks: cm.masks.filter((m) => m.id !== target.id),
					activeMaskId: cm.activeMaskId === target.id ? null : cm.activeMaskId,
				};
				const applied = await commitMasks(r.match.id, next);
				return {
					ok: applied === true,
					verified: applied === true,
					clipId: r.match.id,
					removed: target.name,
				};
			},
		}),

		list_masks: tool({
			description:
				"List all masks on a clip with their geometry and properties.",
			inputSchema: zodSchema(z.object({ clipId: z.string().optional() })),
			needsApproval: requiresApproval("list_masks"),
			execute: async ({ clipId }) => {
				const r = resolveClipStrict(clipId);
				if (r.status === "ambiguous") return resolutionError(r, "clips");
				if (!r.match) return { ok: false, error: "Clip not found." };
				const cm = getMasks(r.match.id);
				return {
					ok: true,
					clipId: r.match.id,
					count: cm.masks.length,
					masks: cm.masks,
					activeMaskId: cm.activeMaskId,
				};
			},
		}),
	};
}
