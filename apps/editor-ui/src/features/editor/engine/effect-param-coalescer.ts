/**
 * engine/effect-param-coalescer.ts
 *
 * Frame-coalesced effect-parameter updates.
 *
 * A slider drag emits an `onValueChange` per pointer move — dozens per
 * second. Dispatching every one of them floods the reducer / subscriber
 * cascade (and the native mirror) with one state command per INPUT EVENT.
 * This module caps that at ONE state command per animation frame per effect
 * while keeping the control responsive:
 *
 *  - the control keeps its own LOCAL DRAFT (the thumb follows the pointer
 *    immediately — no waiting for the store),
 *  - pending values are collected in a MAP KEYED BY
 *    `(clipId, effectId, paramKey)` so two controls moved in the same frame
 *    can never overwrite each other (a single pending slot would),
 *  - the pending batch is flushed SYNCHRONOUSLY on commit / pointer-up, so
 *    the gesture closes on the value the user actually released,
 *  - on teardown the last committed value is flushed FIRST, the scheduled
 *    animation frame is cancelled SECOND, and the gesture is closed LAST —
 *    so a torn-down panel can neither lose a value nor leak an open batch.
 *
 * No asynchronous callback may dispatch a stale value after the gesture has
 * ended: the frame callback only ever emits what is pending at the moment it
 * runs, and a flush empties the pending map.
 *
 * The gesture itself (one drag = one undo entry + one trailing full-quality
 * refresh) is owned by `player/effect-drag.ts`; this module only decides
 * WHEN the values are issued, never what a gesture is.
 */

/** One coalesced parameter change. */
export interface EffectParamUpdate {
	clipId: string;
	effectId: string;
	/** Parameter path — may be dotted for nested params (e.g. "a.b.c"). */
	paramKey: string;
	value: unknown;
}

/** Receives the pending batch (one call per frame, or per flush). */
export type EffectParamUpdateSink = (updates: EffectParamUpdate[]) => void;

/**
 * Canonical pending key. The separator can never occur inside a clip id,
 * an effect id or a parameter path, so two different controls can never
 * share a key.
 */
export function effectParamUpdateKey(
	update: Pick<EffectParamUpdate, "clipId" | "effectId" | "paramKey">,
): string {
	return `${update.clipId}\u0000${update.effectId}\u0000${update.paramKey}`;
}

export interface EffectParamCoalescerOptions {
	/** Called with the pending batch when the frame fires or on a flush. */
	onUpdate: EffectParamUpdateSink;
	/** Frame scheduler (injectable for tests). Defaults to requestAnimationFrame. */
	schedule?: (callback: () => void) => number;
	/** Frame canceller (injectable for tests). Defaults to cancelAnimationFrame. */
	cancel?: (handle: number) => void;
}

import { defaultUnifiedParamScheduler } from "../bridge/command-mailbox";

/** Maximum distinct `(clipId, effectId, paramKey)` entries queued per coalescer. */
export const MAX_PENDING_EFFECT_PARAMS = 256;

function defaultSchedule(callback: () => void): number {
	return defaultUnifiedParamScheduler.schedule(callback);
}

function defaultCancel(handle: number): void {
	defaultUnifiedParamScheduler.cancel(handle);
}

/**
 * Collects effect-parameter updates and issues them at most once per frame.
 */
export class EffectParamCoalescer {
	private readonly pending = new Map<string, EffectParamUpdate>();
	private frame: number | null = null;
	private closed = false;
	private readonly onUpdate: EffectParamUpdateSink;
	private readonly schedule: (callback: () => void) => number;
	private readonly cancel: (handle: number) => void;

	constructor(options: EffectParamCoalescerOptions) {
		this.onUpdate = options.onUpdate;
		this.schedule = options.schedule ?? defaultSchedule;
		this.cancel = options.cancel ?? defaultCancel;
	}

	/** How many updates are waiting for the next frame / flush. */
	get pendingCount(): number {
		return this.pending.size;
	}

	/** True while an animation frame is scheduled. */
	get hasScheduledFrame(): boolean {
		return this.frame !== null;
	}

	/** True once the coalescer was disposed (it never emits again). */
	get isClosed(): boolean {
		return this.closed;
	}

	/**
	 * Queue a value. Repeated calls for the SAME key overwrite the pending
	 * value (newest wins); different keys coexist. At most ONE frame callback
	 * is ever outstanding.
	 */
	queue(update: EffectParamUpdate): void {
		if (this.closed) return;
		const key = effectParamUpdateKey(update);
		if (!this.pending.has(key) && this.pending.size >= MAX_PENDING_EFFECT_PARAMS) {
			const oldestKey = this.pending.keys().next().value;
			if (oldestKey !== undefined) {
				this.pending.delete(oldestKey);
			}
		}
		this.pending.set(key, update);
		if (this.frame !== null) return;
		this.frame = this.schedule(() => {
			this.frame = null;
			if (this.closed) {
				this.pending.clear();
				return;
			}
			this.flush();
		});
	}

	/**
	 * Emit every pending update SYNCHRONOUSLY. Returns how many were emitted
	 * (0 when nothing was pending — a second flush is a no-op, never a
	 * duplicate dispatch).
	 */
	flush(): number {
		if (this.pending.size === 0) return 0;
		const updates = [...this.pending.values()];
		this.pending.clear();
		this.onUpdate(updates);
		return updates.length;
	}

	/** Cancel the scheduled frame callback WITHOUT emitting anything. */
	cancelFrame(): void {
		if (this.frame === null) return;
		this.cancel(this.frame);
		this.frame = null;
	}

	/**
	 * Teardown order that matters: flush the last committed value FIRST,
	 * cancel the scheduled animation frame SECOND, close the coalescer LAST
	 * (after which it never emits again).
	 */
	flushAndCancel(): number {
		const flushed = this.flush();
		this.cancelFrame();
		return flushed;
	}

	/** Full teardown: flush, cancel, then close. */
	dispose(): number {
		const flushed = this.flushAndCancel();
		this.closed = true;
		return flushed;
	}
}

export interface EffectParamGestureOptions extends EffectParamCoalescerOptions {
	/** Open the gesture batch (one drag = one undo entry). */
	beginGesture: () => void;
	/** Close the gesture batch, recording it as ONE undo entry. */
	endGesture: (label: string) => void;
}

/**
 * A coalescer wired to the effect-drag gesture.
 *
 * `begin` opens the batch (slider pointer-down), `change` queues a value,
 * `commit` flushes the final value and closes the batch (pointer-up /
 * keyboard), `dispose` flushes, cancels the frame and closes the batch
 * (unmount). The batch itself is idempotent, so a commit followed by a
 * dispose records exactly ONE undo entry.
 */
export class EffectParamGesture {
	private readonly coalescer: EffectParamCoalescer;
	private open = false;
	private readonly beginGesture: () => void;
	private readonly endGesture: (label: string) => void;

	constructor(options: EffectParamGestureOptions) {
		this.coalescer = new EffectParamCoalescer(options);
		this.beginGesture = options.beginGesture;
		this.endGesture = options.endGesture;
	}

	/** How many updates are still waiting for a frame / flush. */
	get pendingCount(): number {
		return this.coalescer.pendingCount;
	}

	/** True while an animation frame is scheduled. */
	get hasScheduledFrame(): boolean {
		return this.coalescer.hasScheduledFrame;
	}

	/** Open the gesture batch. */
	begin(): void {
		if (this.open) return;
		this.open = true;
		this.beginGesture();
	}

	/** Queue one parameter change for the current frame. */
	change(update: EffectParamUpdate): void {
		// Keyboard edits can arrive without a pointer-down.
		this.begin();
		this.coalescer.queue(update);
	}

	/**
	 * Commit the gesture: flush the final pending value SYNCHRONOUSLY (so the
	 * batch records the value the user released) and only then close the
	 * batch.
	 */
	commit(label: string): void {
		this.coalescer.flush();
		if (this.open) {
			this.open = false;
			this.endGesture(label);
		}
	}

	/**
	 * Emit the pending values without closing the gesture (a discrete action
	 * such as "reset to default" must not be overwritten by a value that is
	 * still queued).
	 */
	flushPending(): number {
		return this.coalescer.flush();
	}

	/**
	 * Teardown: flush the last committed value first, cancel the scheduled
	 * animation frame second, close the gesture last (so no batch leaks).
	 * Returns how many values were flushed.
	 */
	dispose(label = "interrupted effect parameter gesture"): number {
		const flushed = this.coalescer.flushAndCancel();
		if (this.open) {
			this.open = false;
			this.endGesture(label);
		}
		return flushed;
	}
}
