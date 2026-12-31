/**
 * Pure planning for matte revision pointers (no store, no Tauri, no React).
 *
 * A matte set's pixels are immutable per revision (browser/revision-chain);
 * the project only stores a POINTER on each referencing clip. These functions
 * decide which pointers must move to a new revision and which set a source
 * clip already belongs to. `matte-revision.ts` applies them in one gesture
 * batch, so one finished stroke is one undo entry.
 */

import type { Clip, EditorCommand } from "../../engine/engine-core";
import { setClipRotoscopeFlags, updateDetails } from "../../engine/commands";

export interface ClipMaskBag {
	masks: unknown[];
	activeMaskId: string | null;
}

/** The `details.masks` bag, normalized; `null` when the clip has none. */
export function clipMaskBag(clip: Clip): ClipMaskBag | null {
	const bag = clip.details?.masks as
		| { masks?: unknown[]; activeMaskId?: unknown }
		| undefined;
	if (!bag || !Array.isArray(bag.masks)) return null;
	return {
		masks: bag.masks,
		activeMaskId: typeof bag.activeMaskId === "string" ? bag.activeMaskId : null,
	};
}

/** The matte set a mask entry names, or `null` for a geometry-only mask. */
export function matteSetIdOfMask(mask: unknown): string | null {
	if (!mask || typeof mask !== "object") return null;
	const id = (mask as { matteSetId?: unknown }).matteSetId;
	return typeof id === "string" && id.length > 0 ? id : null;
}

/** Browser staging is unnecessary for assets published directly by Rust. */
export function browserMatteReference(mask: unknown): { setId: string; version: number } | null {
  if (!mask || typeof mask !== "object") return null;
  const ref = mask as { matteStorage?: unknown; matteVersion?: unknown };
  if (ref.matteStorage === "native") return null;
  const setId = matteSetIdOfMask(mask);
  if (!setId) return null;
  return { setId, version: typeof ref.matteVersion === "number" ? ref.matteVersion : 0 };
}

/**
 * Commands that move one clip to `version` for `setId`.
 *
 * Covers both carriers of a matte reference: the typed rotoscope stamp and the
 * canonical native mask entry. A clip may carry both; only the fields that
 * actually change produce a command, so a no-op bump costs no undo entry.
 */
export function planMatteRevisionBump(
	clip: Clip,
	setId: string,
	version: number,
): EditorCommand[] {
	const out: EditorCommand[] = [];
	if (clip.rotoscopeMatteSetId === setId && clip.rotoscopeMatteVersion !== version) {
		out.push(setClipRotoscopeFlags(clip.id, { rotoscopeMatteVersion: version }));
	}
	const bag = clipMaskBag(clip);
	if (bag) {
		let changed = false;
		const masks = bag.masks.map((mask) => {
			if (matteSetIdOfMask(mask) !== setId) return mask;
			if ((mask as { matteVersion?: unknown }).matteVersion === version) return mask;
			changed = true;
			return { ...(mask as Record<string, unknown>), matteVersion: version };
		});
		if (changed) {
			out.push(
				updateDetails(clip.id, {
					masks: { masks, activeMaskId: bag.activeMaskId },
				}),
			);
		}
	}
	return out;
}

/** The newest revision any clip references for `setId`, or `null`. */
export function findMatteReferenceVersion(
	clips: Iterable<Clip>,
	setId: string,
): number | null {
	let found: number | null = null;
	for (const clip of clips) {
		if (clip.rotoscopeMatteSetId === setId) {
			const v = clip.rotoscopeMatteVersion;
			if (typeof v === "number" && v >= 1 && (found === null || v > found)) found = v;
		}
		for (const mask of clipMaskBag(clip)?.masks ?? []) {
			if (matteSetIdOfMask(mask) !== setId) continue;
			const v = (mask as { matteVersion?: unknown }).matteVersion;
			if (typeof v === "number" && v >= 1 && (found === null || v > found)) found = v;
		}
	}
	return found;
}

/**
 * The set/version a source clip was already rotoscoped into, if any.
 *
 * Reopening the panel (or continuing right after Apply) must continue the SAME
 * matte set, or every correction would start a brand-new set and leave the
 * clips pointing at the old one.
 */
export function findSubjectMatteSet(
	sourceClipId: string,
	clips: Iterable<Clip>,
): { setId: string; version: number } | null {
	for (const clip of clips) {
		if (clip.type !== "video") continue;
		const details = (clip.details ?? {}) as Record<string, unknown>;
		if (details.isRotoscopeSubject !== true) continue;
		if (details.rotoscopeSourceClipId !== sourceClipId) continue;
		const setId = clip.rotoscopeMatteSetId;
		if (typeof setId !== "string" || setId.length === 0) continue;
		const version = clip.rotoscopeMatteVersion;
		return { setId, version: typeof version === "number" && version >= 1 ? version : 1 };
	}
	return null;
}
