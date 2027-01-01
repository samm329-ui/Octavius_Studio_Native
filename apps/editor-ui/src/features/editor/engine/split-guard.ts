/**
 * Split intents only mean something strictly INSIDE a clip.
 *
 * Pressed with the playhead on (or past) a clip edge, SPLIT_CLIP is declined by
 * the reducers — and under native authority the facade reports a decline of a
 * render-affecting command as a divergence error. That is why cutting at a
 * boundary surfaced as an error instead of doing nothing. Every split call
 * site goes through this guard so the intent is only emitted when it can apply.
 */

import { splitClip } from "./commands";
import { type Clip, type EditorCommand } from "./engine-core";


export function isStrictlySplittable(
	clip: Pick<Clip, "display"> | undefined | null,
	timeMs: number,
): boolean {
	return !!clip && timeMs > clip.display.from && timeMs < clip.display.to;
}

/** First selected id that is a real clip (selection may hold transitions). */
export function firstSelectedClipId(
	selection: readonly string[] | undefined,
	clips: Record<string, Clip>,
): string | null {
	for (const id of selection ?? []) {
		if (clips[id]) return id;
	}
	return null;
}

/** The split command, or `null` when the cut cannot apply. */
export function guardedSplitClip(
	clips: Record<string, Clip>,
	clipId: string | null | undefined,
	timeMs: number,
): EditorCommand | null {
	if (!clipId) return null;
	if (!isStrictlySplittable(clips[clipId], timeMs)) return null;
	return splitClip(clipId, timeMs);
}
