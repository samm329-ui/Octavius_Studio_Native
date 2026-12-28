/**
 * player/effect-drag.ts
 *
 * One effect-slider drag = one undo entry + live preview follow + one
 * full-quality refresh at release.
 *
 * The two halves live in their owner modules — durability in the edit
 * gesture batch (`bridge/native-gesture-batch`), render scheduling in the
 * revision throttle (`player/native-preview-revision`) — because a batched
 * gesture holds the native revision flat (one revision per drag), so the
 * follow renders CANNOT be revision-driven: ticks issue rev-less
 * preview-quality renders directly, newest-wins, while the batch collapses
 * the whole gesture into a single undo entry on both stacks.
 *
 * Panels call `beginEffectDrag` on slider pointer-down, `tickEffectDrag`
 * per value change, and `endEffectDrag(label)` on value commit (plus in
 * unmount cleanup so a torn-down gesture can never leak an open batch or a
 * stuck gesture flag — a leaked flag would defer every trailing refresh
 * indefinitely). All three are idempotent and safe off-shell.
 */

import { editGestureBatch } from "../bridge/native-gesture-batch";
import { drainPendingNativeDispatches } from "../bridge/dispatch-facade";
import {
	noteEffectDragTick,
	setEffectDragGestureActive,
} from "./native-preview-revision";

/** Open the gesture: durability batch + preview-follow window. */
export function beginEffectDrag(): void {
	editGestureBatch.begin();
	setEffectDragGestureActive(true);
}

let pendingTickDrain: Promise<void> | null = null;
let tickQueued = false;

/**
 * One slider movement: coalesced preview-quality render of the value the
 * slider holds right now (at most one per `DRAG_PREVIEW_THROTTLE_MS`;
 * no-op while playing, where the live stream self-heals).
 *
 * A slider updates the local projection before its native command finishes.
 * Coalesce rapid ticks into a single in-flight drain so intermediate moves
 * never queue N redundant waits or fire stale frames out of order.
 */
export function tickEffectDrag(): void {
	tickQueued = true;
	if (pendingTickDrain !== null) return;
	pendingTickDrain = Promise.resolve()
		.then(async () => {
			while (tickQueued) {
				tickQueued = false;
				if (await drainPendingNativeDispatches()) {
					noteEffectDragTick();
				}
			}
		})
		.finally(() => {
			pendingTickDrain = null;
		});
}

/**
 * Commit the gesture: close the preview-follow window, then record the
 * whole drag as ONE undo entry. The single full-quality refresh is owned by
 * the trailing path (end-of-batch native event, or a re-armed timer when a
 * mid-gesture refresh was deferred) — never issued here, so release costs
 * one sharp frame, not two.
 */
export function endEffectDrag(label?: string): void {
	setEffectDragGestureActive(false);
	editGestureBatch.end(label);
}
