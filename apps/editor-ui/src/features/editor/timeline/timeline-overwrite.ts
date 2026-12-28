/**
 * timeline-overwrite.ts
 *
 * Resolve same-lane overlaps when a clip drag is released.
 *
 * The live drag deliberately ignores collision walls (a full track would
 * otherwise clamp the clip back to its origin and read as a dead drag — see
 * `snap-engine.magneticSnap({ allowOverlap })`). That means the committed
 * position can overlap neighbours, and the drop has to decide what happens to
 * them. The policy is the standard overwrite one:
 *
 *   - neighbour fully covered by the dropped clip   → delete it
 *   - overlap on the neighbour's head               → shorten its start
 *   - overlap on the neighbour's tail               → shorten its end
 *   - dropped clip sits inside a longer neighbour   → split it in two
 *
 * Trim values are derived with the same source mapping the engine's own
 * `SPLIT_CLIP` uses: a display time `t` maps to `trim.from + (t - display.from)`.
 *
 * Linked companions (extracted audio) that share the neighbour's display range
 * are edited with it — head/tail trims repeat on them and an inside split
 * carves their tails too — so a video/audio pair never desyncs. A companion
 * with a different range is left alone.
 *
 * Pure planner: it reads the project and returns commands. The caller applies
 * them to the local store and mirrors the same list to Rust in one batch, so
 * both stores resolve the drop identically.
 */

import {
	nanoid,
	type Clip,
	type EditorCommand,
	type KeyframeTrack,
	type Project,
} from "../engine/engine-core";
import { clipIsReversed, clipSourceRate } from "../engine/trim-logic";
import { splitKeyframeTracks } from "../engine/engine-core/split-keyframes";
import { sourceTimeForDisplay } from "../engine/keyframe-engine/source-time";
import {
	addClip,
	clearKeyframesForClip,
	deleteClips,
	setKeyframeTracks,
	updateClipProperties,
} from "../engine/commands";

const EPSILON_MS = 0.5;

type TrimRange = { from: number; to: number };
type KeyframeBag = Record<string, KeyframeTrack>;

/**
 * Single TS mirror of Rust `partition_keyframes_around_overwrite` (A-01).
 * Keyframe times are clip-local ms from `display.from` (ADR D-001): keys at or
 * before `headEnd` stay put, keys at or after `tailStart` are rebased by
 * `-tailStart`, and keys strictly inside the overwritten interval are dropped.
 * Malformed authored data rejects the gesture instead of silently discarding it.
 */
function partitionKeyframeBag(
  bag: KeyframeBag | undefined, headEnd: number, tailStart: number,
): { head: KeyframeBag; tail: KeyframeBag } {
  if (!bag) return { head: {}, tail: {} };
  if (bag.timeRemap?.keyframes?.length) throw new Error("Partial overwrite of animated speed requires a rebased curve");
  const split = (time: number) => {
    const plan = splitKeyframeTracks(bag, time, 0);
    if (!plan) throw new Error("Unsupported or malformed animated curve; overwrite rejected");
    return plan;
  };
  const head = Number.isFinite(headEnd) ? split(headEnd).left : {};
  const tail = Number.isFinite(tailStart) ? split(tailStart).right : {};
  for (const [property, track] of Object.entries(tail)) {
    const authored = bag[property]?.keyframes.find(key => key.time === tailStart);
    if (authored && track.keyframes.length) track.keyframes[0] = { ...track.keyframes[0], id: authored.id };
  }
  return { head, tail };
}

/** Legacy keyframeIds projection must name only the keys this piece owns. */
function idsOfBag(bag: KeyframeBag): string[] {
	const ids: string[] = [];
	for (const track of Object.values(bag)) {
		for (const key of track.keyframes ?? []) {
			if (typeof key?.id === "string") ids.push(key.id);
		}
	}
	return ids;
}

/** Replace a clip's whole bag with the partitioned one (SET merges, so clear first). */
function bagCommands(clipId: string, bag: KeyframeBag): EditorCommand[] {
	const commands: EditorCommand[] = [clearKeyframesForClip(clipId)];
	if (Object.keys(bag).length) commands.push(setKeyframeTracks(clipId, bag));
	return commands;
}

function trimOf(clip: Clip): TrimRange {
	return clip.trim ?? { from: 0, to: clip.display.to - clip.display.from };
}

/** Source interval for a surviving display window, in ascending order. */
function sourceWindow(clip: Clip, display: TrimRange): TrimRange {
	const trim = trimOf(clip);
	const reverse = clipIsReversed(clip);
	const speed = clipSourceRate(clip);
	if (![trim.from, trim.to, speed].every(Number.isFinite) || trim.to <= trim.from) {
		throw new Error(`Invalid source window for clip '${clip.id}'`);
	}
	const boundary = (time: number): number => {
		if (time <= clip.display.from) return reverse ? trim.to : trim.from;
		if (time >= clip.display.to) return reverse ? trim.from : trim.to;
		const value = sourceTimeForDisplay({
			displayMs: time, clipStartMs: clip.display.from,
			trimFrom: trim.from, trimTo: trim.to, speed, reverse,
		});
		return Math.min(trim.to, Math.max(trim.from, value));
	};
	const first = boundary(display.from);
	const last = boundary(display.to);
	if (!Number.isFinite(first) || !Number.isFinite(last) || first === last) {
		throw new Error(`Cannot map overwrite source window for clip '${clip.id}'`);
	}
	return { from: Math.min(first, last), to: Math.max(first, last) };
}

/** Linked companions within the native overwrite boundary epsilon.
 * The link-group ID is required, so nearby unrelated clips are never included.
 */
function linkedPeers(state: Project, clip: Clip): Clip[] {
	if (!clip.linkGroupId) return [];
	return (Object.values(state.clips) as Clip[]).filter(
		(peer) =>
			peer.id !== clip.id &&
			peer.linkGroupId === clip.linkGroupId &&
			Math.abs(peer.display.from - clip.display.from) < EPSILON_MS &&
			Math.abs(peer.display.to - clip.display.to) < EPSILON_MS,
	);
}

/** Keep only the fades attached to the original outer edges. */
function pieceDetails(clip: Clip, display: TrimRange): Clip["details"] {
    const duration = clip.display.to - clip.display.from;
    const fade = (camel: string, snake: string): number => {
        const value = clip.details?.[camel] ?? clip.details?.[snake];
        return typeof value === "number" ? Math.max(0, value) : 0;
    };
    const fadeIn = fade("fadeInMs", "fade_in_ms");
    const fadeOut = fade("fadeOutMs", "fade_out_ms");
    for (const cut of [display.from - clip.display.from, display.to - clip.display.from]) {
        if (cut > 0 && cut < duration && (cut < fadeIn || cut > duration - fadeOut)) {
            throw new Error(`Overwrite cuts inside a fade for clip '${clip.id}'`);
        }
    }
    const details = { ...clip.details };
    if (display.from > clip.display.from) {
        for (const key of ["fadeInMs", "fade_in_ms"]) if (key in details) details[key] = 0;
    }
    if (display.to < clip.display.to) {
        for (const key of ["fadeOutMs", "fade_out_ms"]) if (key in details) details[key] = 0;
    }
    return details;
}

function trimCommand(clip: Clip, display: { from: number; to: number }): EditorCommand {
	return updateClipProperties(clip.id, {
		display,
		trim: sourceWindow(clip, display),
		details: pieceDetails(clip, display),
	});
}

function tailPiece(clip: Clip, from: number, linkGroupId: string | undefined): Clip {
	const display = { from, to: clip.display.to };
	return {
		...clip,
		id: nanoid(),
		display,
		trim: sourceWindow(clip, display),
		details: pieceDetails(clip, display),
		linkGroupId,
	};
}

/**
 * Plan the overwrite commands for every moved clip against its own lane.
 *
 * `movedIds` is the drag's whole link group: those clips are excluded from
 * neighbour resolution (they are being placed, not overwritten). Clips on
 * other lanes are untouched — a vertical drag only rewrites the lane it lands
 * on, matching per-track overwrite.
 */
export function planOverwriteCommands(
	state: Project,
	movedIds: Iterable<string>,
): EditorCommand[] {
	const moved = new Set(movedIds);
	const commands: EditorCommand[] = [];
	const handled = new Set<string>();

	for (const movedId of moved) {
		const moving = state.clips[movedId];
		if (!moving) continue;
		// A locked lane is the editor's promise its contents do not move.
		if (state.tracks[moving.trackId]?.locked === true) continue;
		const laneStart = moving.display.from;
		const laneEnd = moving.display.to;
		if (!(laneEnd - laneStart > EPSILON_MS)) continue;

		for (const neighbor of Object.values(state.clips) as Clip[]) {
			if (neighbor.trackId !== moving.trackId) continue;
			if (moved.has(neighbor.id) || handled.has(neighbor.id)) continue;
			const overlapStart = Math.max(laneStart, neighbor.display.from);
			const overlapEnd = Math.min(laneEnd, neighbor.display.to);
			if (overlapEnd - overlapStart <= EPSILON_MS) continue;

			const group = [neighbor, ...linkedPeers(state, neighbor)];
			// Content commands can expand a link group even when its members have
			// different display bounds. Reject the whole plan if any such member
			// is locked; skipping it would leave the moved clip overlapping it.
			const linkedMembers = neighbor.linkGroupId
				? Object.values(state.clips).filter((member) => member.linkGroupId === neighbor.linkGroupId)
				: [neighbor];
			if (linkedMembers.some((member) => state.tracks[member.trackId]?.locked === true)) {
				throw new Error("Overwrite requires editing a linked clip on a locked track");
			}
			for (const member of group) handled.add(member.id);

			const coversWhole =
				neighbor.display.from >= laneStart - EPSILON_MS &&
				neighbor.display.to <= laneEnd + EPSILON_MS;
			if (coversWhole) {
				// DELETE cascades through the link group on both sides.
				commands.push(deleteClips([neighbor.id]));
				continue;
			}

			for (const member of group) {
				if ((state.keyframesByClip?.[member.id]?.timeRemap?.keyframes?.length ?? 0) > 1) {
					throw new Error(`Partial overwrite of animated speed requires a rebased curve for clip '${member.id}'`);
				}
			}
			const coversHead = neighbor.display.from < laneStart;
			const coversTail = neighbor.display.to > laneEnd;

			if (coversHead && coversTail) {
				// Dropped clip sits inside the neighbour: carve the tail out as
				// new clips so the remainder stays linked as a pair.
				const rightGroupId = nanoid();
				for (const member of group) {
					const { head, tail } = partitionKeyframeBag(
						state.keyframesByClip?.[member.id],
						laneStart - member.display.from,
						laneEnd - member.display.from,
					);
					if (laneStart - member.display.from > EPSILON_MS) {
						commands.push(trimCommand(member, { from: member.display.from, to: laneStart }));
						commands.push(updateClipProperties(member.id, { keyframeIds: idsOfBag(head) }));
						commands.push(...bagCommands(member.id, head));
					} else {
						commands.push(deleteClips([member.id]));
					}
					if (member.display.to - laneEnd > EPSILON_MS) {
						const link = member.linkGroupId ? rightGroupId : undefined;
						const piece = tailPiece(member, laneEnd, link);
						piece.keyframeIds = idsOfBag(tail);
						commands.push(addClip(piece, member.trackId));
						commands.push(...bagCommands(piece.id, tail));
					}
				}
				continue;
			}

			if (coversHead) {
				for (const member of group) {
					const { head } = partitionKeyframeBag(
						state.keyframesByClip?.[member.id],
						laneStart - member.display.from,
						Number.POSITIVE_INFINITY,
					);
					commands.push(trimCommand(member, { from: member.display.from, to: laneStart }));
					commands.push(updateClipProperties(member.id, { keyframeIds: idsOfBag(head) }));
					commands.push(...bagCommands(member.id, head));
				}
				continue;
			}

			if (coversTail) {
				for (const member of group) {
					const { tail } = partitionKeyframeBag(
						state.keyframesByClip?.[member.id],
						Number.NEGATIVE_INFINITY,
						laneEnd - member.display.from,
					);
					commands.push(trimCommand(member, { from: laneEnd, to: member.display.to }));
					commands.push(updateClipProperties(member.id, { keyframeIds: idsOfBag(tail) }));
					commands.push(...bagCommands(member.id, tail));
				}
			}
		}
	}

	return commands;
}
