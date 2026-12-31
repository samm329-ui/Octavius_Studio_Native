/**
 * Mask keyframe storage, provenance tracking, and invalidation.
 */

import { dispatchEditorCommand } from "../../bridge/dispatch-facade";
import { mergeMaskTrackingKeys } from "./merge-mask-tracking-keys";
import { setKeyframeTracks, removeKeyframeTracks } from "../../engine/commands";
import { seekToTimeMs } from "../../player/native-seek";
import { nanoid } from "../../engine/engine-core";
import type { Keyframe, KeyframeTrack } from "../../engine/keyframe-engine";
import { getClipLocalTimeMs } from "../../engine/clip-time";
import { getKeyframesDirect } from "../../store/use-keyframe-store";
import {
	MASK_TRACK_DEFAULTS,
	MASK_TRACK_SUFFIXES,
	maskTrackProperty,
} from "../../player/mask-tracking";
import type { DirectionRun, ClipTiming } from "./mask-tracking-run";
import { readClipTiming } from "./mask-tracking-run";

/**
 * Write generated tracking keyframes with provenance `source: "tracking"`.
 */
export function writeMaskAffineTracks(
	clipId: string,
	maskId: string,
	runs: DirectionRun[],
): void {
	const windows = runs
		.filter((run) => run.keyframes.length > 0)
		.map((run) => {
			const offsets = run.keyframes.map((k) => k.time);
			return {
				from: run.startLocalMs + Math.min(...offsets),
				to: run.startLocalMs + Math.max(...offsets),
			};
		});
	const inWindow = (time: number) =>
		windows.some((w) => time >= w.from - 1e-6 && time <= w.to + 1e-6);

	const existing = getKeyframesDirect()[clipId] ?? {};
	const tracks: Record<string, KeyframeTrack> = {};
	for (const suffix of MASK_TRACK_SUFFIXES) {
		const property = maskTrackProperty(maskId, suffix);
		const previous = existing[property] as KeyframeTrack | undefined;
		// Keep existing keys outside window, and inside window keep user-authored corrections
		const kept = (previous?.keyframes ?? []).filter(
			(k) => !inWindow(k.time) || (k as { source?: string }).source !== "tracking",
		);
		const added: Keyframe[] = [];
		for (const run of runs) {
			for (const k of run.keyframes) {
				added.push({
					id: nanoid(),
					time: run.startLocalMs + k.time,
					value: k[suffix],
					interpolation: "linear",
					source: "tracking",
				});
			}
		}
		const deduped = mergeMaskTrackingKeys([...kept, ...added]);
		tracks[property] = {
			property,
			keyframes: deduped,
			defaultValue: previous?.defaultValue ?? MASK_TRACK_DEFAULTS[suffix],
			valueTypeName: "number",
		};
	}
	void dispatchEditorCommand(setKeyframeTracks(clipId, tracks));
}

/** Move the playhead to the previous/next keyframe of the mask's path. */
export function seekToMaskKeyframe(
	clipId: string,
	maskId: string,
	direction: "prev" | "next",
): boolean {
	const timing = readClipTiming(clipId);
	if (!timing) return false;
	const track = getKeyframesDirect()[clipId]?.[maskTrackProperty(maskId, "tx")];
	if (!track || track.keyframes.length === 0) return false;
	const now = getClipLocalTimeMs(clipId);
	const times = track.keyframes.map((k) => k.time);
	const target =
		direction === "prev"
			? [...times].reverse().find((t) => t < now - 1e-6)
			: times.find((t) => t > now + 1e-6);
	if (target === undefined) return false;
	// PLAY-001A: authoritative seek pathway (store + native seeks).
	seekToTimeMs((cmd) => { void dispatchEditorCommand(cmd); }, timing.displayFrom + target);
	return true;
}

/** True when the mask has any tracked keyframes. */
export function hasMaskTrack(clipId: string, maskId: string): boolean {
	const track = getKeyframesDirect()[clipId]?.[maskTrackProperty(maskId, "tx")];
	return !!track && track.keyframes.length > 0;
}

/** First tracked keyframe time (clip-local ms), or null when untracked. */
export function maskTrackSeedTimeMs(clipId: string, maskId: string): number | null {
	const track = getKeyframesDirect()[clipId]?.[maskTrackProperty(maskId, "tx")];
	if (!track || track.keyframes.length === 0) return null;
	return track.keyframes[0].time;
}

/** Drop every affine channel of a mask. */
export function removeMaskTracks(clipId: string, maskId: string): void {
	const existing = getKeyframesDirect()[clipId];
	if (!existing) return;
	const properties = MASK_TRACK_SUFFIXES.map((suffix) => maskTrackProperty(maskId, suffix))
		.filter((property) => existing[property]);
	if (properties.length === 0) return;
	void dispatchEditorCommand(removeKeyframeTracks(clipId, properties));
}

/**
 * Invalidate downstream tracking keyframes at and after frame t (for manual correction).
 * Preserves user-authored keyframes (`source !== "tracking"`).
 */
export function invalidateDownstreamTracking(clipId: string, maskId: string, fromLocalMs: number): void {
	const existing = getKeyframesDirect()[clipId];
	if (!existing) return;
	const tracks: Record<string, KeyframeTrack> = {};
	for (const suffix of MASK_TRACK_SUFFIXES) {
		const prop = maskTrackProperty(maskId, suffix);
		const track = existing[prop];
		if (track) {
			tracks[prop] = {
				...track,
				keyframes: track.keyframes.filter((k) => {
					// Keys prior to correction timestamp always survive
					if (k.time < fromLocalMs - 1e-6) return true;
					// Downstream keys: keep user-authored corrections, drop only tracking-generated keys
					return (k as { source?: string }).source !== "tracking";
				}),
			};
		}
	}
	if (Object.keys(tracks).length > 0) {
		void dispatchEditorCommand(setKeyframeTracks(clipId, tracks));
	}
}
