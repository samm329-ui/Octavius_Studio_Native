/**
 * player/native-preview-revision.ts
 *
 * Paused-preview freshness: the native render worker only streams while the
 * transport is playing, so a content edit made while paused would otherwise
 * leave the previous revision's pixels on screen (e.g. removing clip A and
 * adding clip B keeps showing A's first frame).
 *
 * This module subscribes to native `project-changed` revisions and schedules
 * one debounced on-demand refresh for render-relevant changes. Transport
 * mirrors (`ui`, selection, zoom) never qualify, and while playing the live
 * stream self-heals from the invalidated snapshot, so nothing is scheduled.
 *
 * Lives in its own module because `native-preview-scrub.ts` is structurally
 * forbidden from owning timers.
 */

import {
	isRenderRelevantChange,
	nativePreviewScrubber,
	refreshNativePreviewNow,
	type PreviewRefreshOpts,
	type PreviewRequestReason,
} from "./native-preview-scrub";
import { getNativeTransport } from "./native-transport";
import { isNativeShell } from "../bridge/native-event-bridge";
import { getLastSeenNativeRevision } from "../bridge/native-revision-mirror";
import { pvLog } from "../bridge/preview-diag";
import { invalidatePreviewReadback } from "../preview-readback/preview-readback";

/** Trailing-edge debounce so a burst of edits costs one FINAL refresh, not N. */
export const REVISION_REFRESH_DEBOUNCE_MS = 120;

/** Active-burst throttle: while revisions stream in, request an interactive
 * preview at most this often instead of one render per edit.
 * The trailing debounce above still fires the final full-quality refresh
 * when the burst ends. Tune from `native_preview` stage timings.
 *
 * 33 ms ≈ 30 preview updates per second, which is the stated target for a
 * slider drag. It is deliberately NOT smaller: each interactive render
 * costs a real raster (measured ~19–32 ms for a drag frame), so asking for
 * more than ~30/s would queue frames nobody can look at and push the
 * *visible* latency up, not down — the preview publishes the NEWEST frame,
 * so a queue of intermediates is dropped work that delayed the useful one.
 */
export const DRAG_PREVIEW_THROTTLE_MS = 33;

let revisionRefreshTimer: ReturnType<typeof setTimeout> | null = null;
/** Open effect-slider gesture (pointer-down → commit). While open, the
 * trailing full-quality refresh below is deferred: a mid-drag pause must
 * stay at preview quality, with exactly one full refresh at release. */
let dragGestureActive = false;
/** A trailing refresh was deferred by an open gesture and is still owed. */
let gestureDeferredRefresh = false;
/** Wall time of the last refresh issued from this module (leading or trailing). */
let lastIssuedAt = 0;
/** Native revision of the last refresh issued (`-1` = none yet). */
let lastIssuedRev = -1;
/** Throttled-away/deduped samples since the last summary line (spam control). */
let dragSkipped = 0;
let dragSkippedWindowStart = 0;
/** Clock seam: production reads `Date.now()`; tests inject a virtual one so
 * the observed ~19 ms slider cadence against a ~220 ms render can be
 * reproduced deterministically (see the drag regression contract test). */
let clock: () => number = () => Date.now();

/**
 * The newest native revision observed, or `0` when unknown (off-shell,
 * tests, or no event seen yet). Dedup only applies to known revisions —
 * an unknown revision must never suppress a refresh.
 */
function observedRev(): number {
	try {
		const rev = getLastSeenNativeRevision();
		return typeof rev === "number" && rev > 0 ? rev : 0;
	} catch {
		return 0;
	}
}

function noteSkipped(now: number, detail: string): void {
	dragSkipped += 1;
	if (isNativeShell() && now - dragSkippedWindowStart >= 1000) {
		pvLog(`revision-throttle skipped ${dragSkipped} intermediate/duplicate revision(s) in the last second (${detail})`);
		dragSkipped = 0;
		dragSkippedWindowStart = now;
	}
}

/** How a refresh is issued. Overridable in tests to count issues without a shell. */
export type RevisionIssueFn = (opts: PreviewRefreshOpts) => void;

function defaultIssue(opts: PreviewRefreshOpts): void {
	refreshNativePreviewNow(opts);
}

/**
 * React to a native `project-changed` revision while paused. Safe to call
 * for every revision — irrelevant ones return before touching timers.
 *
 * Scheduling policy (latest-value, no starvation):
 * - FIRST edit of a burst issues an interactive refresh immediately
 *   (leading edge, `hardCancel: false` so the in-flight render is never
 *   cancelled by a content revision — its stale result is discarded at
 *   publish time and the queued latest target renders next).
 * - RAPID follow-ups issue at most one refresh per
 *   `DRAG_PREVIEW_THROTTLE_MS`, and only when the revision actually
 *   advanced (same-revision repeats render identical pixels).
 * - When the burst ends, the trailing-edge timer fires ONE final
 *   full-quality refresh — unless the newest revision was already
 *   rendered, in which case it is skipped by revision, not by time.
 */
export function noteNativeProjectRevision(
	changed: readonly string[],
	issue: RevisionIssueFn = defaultIssue,
	observeRev: () => number = observedRev,
): void {
	if (!isRenderRelevantChange(changed)) return;
	invalidatePreviewReadback();
	if (getNativeTransport()?.playing === true) {
		if (isNativeShell()) pvLog(`revision [${changed.join(",")}] ignored (playing; stream self-heals)`);
		return;
	}
	const now = clock();
	const rev = observeRev();
	const reset = revisionRefreshTimer !== null;
	if (reset && revisionRefreshTimer !== null) clearTimeout(revisionRefreshTimer);

	const revAdvanced = rev <= 0 || rev !== lastIssuedRev;
	if (revAdvanced && now - lastIssuedAt >= DRAG_PREVIEW_THROTTLE_MS) {
		lastIssuedAt = now;
		lastIssuedRev = rev;
		if (isNativeShell()) {
			pvLog(`revision [${changed.join(",")}] rev=${rev} → interactive refresh${reset ? " (burst)" : " (leading edge)"}`);
		}
		// Content revision at the same playhead: queue without cancelling the
		// in-flight render (PREVIEW_FIX 2.1/2.3). Seeks still hard-cancel via
		// noteTransport → refreshAt's default.
		issue({ hardCancel: false, reason: "drag", rev: rev > 0 ? rev : undefined });
	} else {
		noteSkipped(now, revAdvanced ? "throttle window" : `rev=${rev} already rendered`);
	}

	if (isNativeShell()) {
		pvLog(`revision [${changed.join(",")}] ${reset ? "reset" : "scheduled"} final refresh in ${REVISION_REFRESH_DEBOUNCE_MS}ms`);
	}
	armFinalRefreshTimer(issue, observeRev);
}

/** (Re)arm the single trailing full-quality refresh. Exactly one timer
 * exists at a time; a racing end-of-batch native event resets (not joins)
 * it, so a burst still costs one final refresh, never N. */
function armFinalRefreshTimer(
	issue: RevisionIssueFn = defaultIssue,
	observeRev: () => number = observedRev,
	// True only for the gesture-release re-arm below: the deferred refresh
	// is OWED at full quality (the leading drag rendered the same revision
	// at preview quality), so the already-rendered skip must not apply.
	// The normal path keeps its exact current skip semantics.
	forceFull = false,
): void {
	revisionRefreshTimer = setTimeout(() => {
		revisionRefreshTimer = null;
		// Mid-gesture pause (the evidenced 94–96 ms full renders during a
		// drag): stay at preview quality and remember the debt. The release
		// (`setEffectDragGestureActive(false)`) re-arms this same timer, so
		// the owed refresh fires exactly once, after the gesture ends.
		if (dragGestureActive) {
			gestureDeferredRefresh = true;
			if (isNativeShell()) pvLog(`revision debounce deferred (gesture active; owed at release)`);
			return;
		}
		const finalRev = observeRev();
		if (!forceFull && finalRev > 0 && finalRev === lastIssuedRev) {
			if (isNativeShell()) pvLog(`revision debounce skipped (rev=${finalRev} already rendered)`);
			return;
		}
		lastIssuedAt = clock();
		lastIssuedRev = finalRev;
		if (isNativeShell()) pvLog(`revision debounce fired → final full-quality refresh (rev=${finalRev})`);
		issue({ hardCancel: false, reason: "revision", rev: finalRev > 0 ? finalRev : undefined });
	}, REVISION_REFRESH_DEBOUNCE_MS);
}

/**
 * Throttled interactive refresh for an active slider/drag gesture.
 *
 * Now an alias: `noteNativeProjectRevision` above implements the same
 * adaptive leading-edge throttle internally, so gesture samples and discrete
 * edits share one policy and one trailing final refresh. Kept exported so
 * existing callers and tests keep working.
 */
export function noteNativeDragRevision(changed: readonly string[], issue: RevisionIssueFn = defaultIssue): void {
	noteNativeProjectRevision(changed, issue);
}

/** True while an effect-slider gesture is open (diagnostics and tests). */
export function isEffectDragGestureActive(): boolean {
	return dragGestureActive;
}

/**
 * Open/close the effect-drag gesture window (called alongside the edit
 * gesture batch: begin on slider pointer-down, end on value commit).
 *
 * While open, trailing full-quality refreshes are deferred, never issued —
 * a mid-drag pause renders nothing new, and the owed refresh fires exactly
 * once after release. Closing with a deferred refresh owed re-arms the
 * standard trailing timer, so it shares one timer with (not one refresh
 * beside) any racing end-of-batch native event.
 */
export function setEffectDragGestureActive(
	active: boolean,
	issue: RevisionIssueFn = defaultIssue,
	observeRev: () => number = observedRev,
): void {
	if (active === dragGestureActive) return;
	dragGestureActive = active;
	if (active) return;
	if (gestureDeferredRefresh) {
		gestureDeferredRefresh = false;
		if (isNativeShell()) pvLog(`gesture released with a deferred refresh owed → re-arming final refresh`);
		armFinalRefreshTimer(issue, observeRev, true);
	}
}

/**
 * One gesture tick: issue a throttled preview-quality (`reason: "drag"`)
 * render for the value the slider holds RIGHT NOW.
 *
 * Independent of native revision advancement by construction: a batched
 * gesture holds the native revision flat (one revision per drag), so ticks
 * are rev-less and the scrubber serves them newest-wins (single in flight,
 * newest queued; rev-less requests never dedup while idle). At most one
 * issue per `DRAG_PREVIEW_THROTTLE_MS`; while playing the live stream
 * self-heals and ticks are no-ops.
 */
export function noteEffectDragTick(issue: RevisionIssueFn = defaultIssue): void {
	if (getNativeTransport()?.playing === true) return;
	const now = clock();
	if (now - lastIssuedAt < DRAG_PREVIEW_THROTTLE_MS) {
		noteSkipped(now, "drag-tick throttle window");
		return;
	}
	lastIssuedAt = now;
	issue({ hardCancel: false, reason: "drag" });
}

/** Test-only reset for the debounce timer and issue watermarks. */
export function __resetRevisionRefreshForTests(): void {
	if (revisionRefreshTimer !== null) {
		clearTimeout(revisionRefreshTimer);
		revisionRefreshTimer = null;
	}
	if (failureRetryTimer !== null) {
		clearTimeout(failureRetryTimer);
		failureRetryTimer = null;
	}
	lastIssuedAt = 0;
	lastIssuedRev = -1;
	dragGestureActive = false;
	gestureDeferredRefresh = false;
	lastFailureRetryAt = 0;
	failureRetryIssue = null;
	dragSkipped = 0;
	dragSkippedWindowStart = 0;
	clock = () => Date.now();
}

/** Test-only clock override (`null` restores the production clock). */
export function __setClockForTests(fn: (() => number) | null): void {
	clock = fn ?? (() => Date.now());
}

/** Delay before the single bounded retry of a failed same-playhead request. */
export const PREVIEW_FAILURE_RETRY_MS = 250;
/** Minimum gap between two failure retries: a retry never re-arms inside this window. */
export const PREVIEW_FAILURE_RETRY_COOLDOWN_MS = 5000;

let lastFailureRetryAt = 0;
let failureRetryTimer: ReturnType<typeof setTimeout> | null = null;
/** Test seam for the retry issue path (`null` = production default). */
let failureRetryIssue: RevisionIssueFn | null = null;

/** Test-only override for the failure-retry issue path. */
export function __setFailureRetryIssueForTests(fn: RevisionIssueFn | null): void {
	failureRetryIssue = fn;
}

/**
 * Bounded recovery for a failed on-demand request (called from the
 * scrubber's `onRequestFailed`, which owns no timers by architecture).
 *
 * Same-playhead failures (revision / drag / manual) retry at the current
 * playhead. PLAY-001B: seek/transport failures retry at their FAILED
 * position (`failedMs`) — but only while that position is still the native
 * transport's playhead when the retry fires, so a newer user seek always
 * wins outright and a stale position never re-renders (the latest-value
 * invariant). A seek/transport failure without a position never retries.
 * The cooldown makes a permanent failure cost at most one extra request
 * per burst — a retry never schedules another retry.
 */
export function noteNativePreviewRequestFailed(
	reason: PreviewRequestReason,
	failedMs?: number,
): void {
	const positioned = reason === "transport" || reason === "seek";
	if (positioned && (typeof failedMs !== "number" || !Number.isFinite(failedMs))) return;
	if (getNativeTransport()?.playing === true) return;
	const now = clock();
	if (now - lastFailureRetryAt < PREVIEW_FAILURE_RETRY_COOLDOWN_MS) return;
	lastFailureRetryAt = now;
	if (failureRetryTimer !== null) clearTimeout(failureRetryTimer);
	if (isNativeShell()) {
		pvLog(`failure-retry armed for reason=${reason} (fires in ${PREVIEW_FAILURE_RETRY_MS}ms if idle)`);
	}
	failureRetryTimer = setTimeout(() => {
		failureRetryTimer = null;
		if (nativePreviewScrubber.isBusy()) return;
		if (positioned) {
			// Latest-value guard: only retry if the transport still sits at
			// the failed position. A mirror that has not reported yet (null)
			// cannot contradict it; a moved playhead means a newer seek owns
			// the monitor and its own request is already in flight/landed.
			const current = getNativeTransport();
			if (current && Math.abs(current.playhead_ms - (failedMs as number)) > 0.5) return;
		}
		if (isNativeShell()) {
			pvLog(`failure-retry firing (reason=${reason})`);
		}
		(failureRetryIssue ?? defaultIssue)({
			hardCancel: false,
			reason,
			...(positioned ? { timeMs: failedMs } : {}),
		});
	}, PREVIEW_FAILURE_RETRY_MS);
}
