/**
 * player/native-preview-scrub.ts
 *
 * GATE 1.3 (follow-up) — the on-demand frame path.
 *
 * THE GAP THIS CLOSES
 * -------------------
 * `octavius://preview-frame` only streams while the transport is **playing** (the
 * Rust render loop is gated on `preview.enabled && playing`). So the moment the
 * user pauses — or scrubs while paused — the monitor keeps showing the last frame
 * from the last playing moment. A preview that freezes when you pause is not a
 * preview you can compare anything against.
 *
 * `octavius_render_frame` exists for exactly this (lib.rs: "Scrub/seek frames are
 * requested on demand"). This module is what requests them.
 *
 * WHEN A FRAME IS REQUESTED
 * -------------------------
 * Event-driven, never polled. The trigger is a **transport snapshot that is not
 * playing**, which covers every case in one rule:
 *   - pause (via the command or the clock's final tick) → the exact frame at the
 *     pause position, replacing the approximate last-streamed one;
 *   - seek while paused → the frame at the new position;
 *   - step-frame while paused → same;
 *   - enabling preview while already paused → the toggle calls `refreshNow()`.
 * While playing, nothing is requested: the stream is already delivering frames,
 * and an on-demand request would render the same pixels a second time.
 *
 * COALESCING — why not one request per playhead change
 * ----------------------------------------------------
 * A drag-scrub emits a seek per pointer move. Requesting a frame for each would
 * queue dozens of full renders the user never sees, and they could arrive out of
 * order. So at most **one request is in flight**, and while it is, only the
 * **latest** target is remembered — intermediate positions are dropped because
 * only the newest is worth rendering. That also bounds the queue at one by
 * construction, so a slow render cannot back up.
 *
 * WHAT IT DOES NOT DO
 * -------------------
 * It never writes the playhead, the store or the project — it only produces
 * pixels, through the mirror's single writer. There is no timer here and no
 * second clock: the requested time always comes from the transport's own snapshot
 * or from the authoritative playhead ref.
 */

import { isNativeShell } from "../bridge/native-event-bridge";
import {
	noteFailed,
	notePausedStill,
	noteRenderCompleted,
	noteRenderRequested,
} from "./playback-diagnostics";
import { pvLog, pvLogThrottled, pvWarn } from "../bridge/preview-diag";
import { isMatteStagingPending } from "../rotoscope/bridge/matte-readiness";
import { livePlayheadRef } from "./live-playhead";
import {
	type NativePreviewImage,
	isNativePreviewInstalled,
	publishNativePreviewImage,
	retryNativePreviewStream,
	NATIVE_BUILD_REV,
} from "./native-preview";
import {
	cancelInFlightNativePreviewRender,
	isNativePreviewEnabled,
	requestNativeFrame,
	getNativePreviewDisplaySize,
} from "./native-preview-driver";
import {
	getNativeTransport,
	type NativePlaybackTransport,
} from "./native-transport";

/**
 * Matches the Rust `RENDER_SUPERSEDED_MESSAGE`: a newer preview request made
 * this one obsolete mid-flight. Benign by design — a newer frame is on its
 * way, so nothing is published and nothing is reported.
 */
export const SUPERSEDED_RENDER_MESSAGE = "preview render superseded by newer request" as const;

/** Why an on-demand frame was requested. Travels to Rust as `reason` so both sides correlate. */
export type PreviewRequestReason = "transport" | "seek" | "revision" | "drag" | "manual";

/** Monotonic preview request ID correlating UI requests with Rust work. */
let previewRequestSeq = 0;
export function nextPreviewRequestId(): number {
	previewRequestSeq += 1;
	return previewRequestSeq;
}

/** Slices whose mutation can change program-monitor pixels. */
const RENDER_RELEVANT_SLICES = new Set([
	"clips",
	"tracks",
	"sequences",
	"transitions",
	"effects",
	"keyframesByClip",
	"fonts",
	"mediaAssets",
	"background",
	"globalGrading",
	"project",
]);

/**
 * True when a `project-changed` payload can alter rendered pixels. Transport
 * mirrors (`ui`, selection, zoom) never do.
 */
export function isRenderRelevantChange(changed: readonly string[]): boolean {
	return changed.some((slice) => RENDER_RELEVANT_SLICES.has(slice));
}

/** Everything the scrubber touches, injectable so the coalescing is testable. */
export interface NativePreviewScrubDeps {
	/** Render one frame at `timeMs`. Resolves `null` outside the shell. */
	requestFrame: (
		timeMs: number,
		meta: { reqId: number; reason: PreviewRequestReason },
	) => Promise<NativePreviewImage | null>;
	/** Hand the pixels to the mirror. */
	publish: (image: NativePreviewImage) => void;
	/** Whether the render loop is on. */
	isEnabled: () => boolean;
	/** Whether the mirror is still installed. */
	isInstalled: () => boolean;
	/**
	 * False while a matte revision the project references is still being
	 * staged. Requesting now would render `missingMatte: "fail"`; the stager
	 * refreshes the monitor once the pass settles.
	 */
	isReady?: () => boolean;
	/** The authoritative playhead, for the explicit "refresh now" path. */
	playheadMs: () => number;
	/** Whether the native transport is playing. While playing, the stream owns pixels. */
	isPlaying?: () => boolean;
	/** Retry a failed live subscription. Called at most once per transport transition. */
	retryStream?: () => void;
	/** Called when a request rejects. */
	onError?: (err: unknown) => void;
	/**
	 * Called with the failed request's reason + playhead after `onError`.
	 * The scrubber owns NO timers by architecture (see the contract test),
	 * so bounded failure recovery lives in the revision module, which owns
	 * the timer: production wires this to its retry scheduler, tests inject
	 * a counter. Superseded renders never reach this — only real failures.
	 */
	onRequestFailed?: (failed: { reason: PreviewRequestReason; ms: number }) => void;
	/**
	 * Current output configuration for the dedup key (`0x0` = derived).
	 * Optional so pure coalescing tests inject only the core deps; the
	 * production scrubber reads the driver's display size. A resize changes
	 * pixels for identical (playhead, revision), so it must break dedup.
	 */
	outputSize?: () => { width: number; height: number } | null;
	/**
	 * Out-of-band cancel for the in-flight render (optional, so the pure
	 * coalescing tests inject only the core deps). The shell supersedes an
	 * in-flight render only when the preview generation moves; without this a
	 * slow request (bad media decode) would block the queued newest target
	 * until it settles on its own. Fired at most once per queued wait.
	 */
	cancelInFlight?: () => void;
}

export interface PreviewRefreshOpts {
	hardCancel?: boolean;
	reason?: PreviewRequestReason;
	/**
	 * PLAY-001: explicit target for `refreshNow` only. The caller that just
	 * committed a position (e.g. playhead-drag release) knows the exact
	 * final ms, while `livePlayheadRef` still lags until the seek response
	 * lands — overriding here requests the drop frame, not a stale one.
	 * `refreshAt` ignores it (its positional argument is the target).
	 */
	timeMs?: number;
	/**
	 * Native project revision this request renders. Known only on the
	 * revision path (the revision module attaches it); seeks/transports
	 * leave it undefined and always render. Used solely to skip an
	 * identical request — same playhead, same revision, same quality — while
	 * idle.
	 */
	rev?: number;
}

export interface NativePreviewScrubber {
	/**
	 * Request a frame at `timeMs`, coalescing with anything in flight.
	 * Returns whether the request was accepted (issued or queued). A gate
	 * drop (disabled / not installed / playing / matte staging) returns
	 * `false` so callers can avoid consuming dedup state for a frame that
	 * was never requested (PLAY-001B).
	 */
	refreshAt(timeMs: number, opts?: PreviewRefreshOpts): boolean;
	/**
	 * React to an applied transport snapshot. Requests a frame **only when it is
	 * not playing**, which is the whole trigger rule.
	 *
	 * `playPending` covers the window between a Play command being issued and
	 * the transport snapshot that says `playing: true`: the preroll owns the
	 * pixels then, so the paused on-demand path must already be idle (otherwise
	 * it would race the first stream frame).
	 */
	noteTransport(transport: NativePlaybackTransport, playPending?: boolean): void;
	/** Request a frame at the current authoritative playhead. */
	refreshNow(opts?: PreviewRefreshOpts): void;
	/** True while a request is in flight (diagnostics and tests). */
	isBusy(): boolean;
}

export function createNativePreviewScrubber(
	deps: NativePreviewScrubDeps,
): NativePreviewScrubber {
	/** The target waiting behind the in-flight request. `null` = nothing queued. */
	let queued: { ms: number; reason: PreviewRequestReason } | null = null;
	let inFlight = false;
	let activeTimeMs: number | null = null;
	let requestEpoch = 0;
	let lastStreamRetrySequence: number | null = null;
	/**
	 * Newest paused transport sequence already served with an on-demand
	 * frame. A pause lands TWICE — the command response, then the clock's
	 * own final tick with the same sequence and frozen playhead — and the
	 * second application used to cancel the first render ~40 ms in and start
	 * over (the pause→cancel→restart→missing-completion signature). Same
	 * sequence while paused renders identical pixels, so it is served once.
	 * Reset on every playing transition: a pause after playback is new work.
	 */
	let lastPausedSequence: number | null = null;
	/** One cancel per queued wait: see the `inFlight` branch of `refreshAt`. */
	let cancelSent = false;
	/**
	 * Latest-value dedup: the (playhead, revision, output size) of the last
	 * request this scrubber issued. A repeat for identical state while idle
	 * renders identical pixels, so it is skipped — but ONLY when the
	 * revision is known (rev > 0). Cleared on every invalidation
	 * (playing/disable/teardown/resize/failure) so a skipped-then-changed
	 * world can never park on stale pixels.
	 */
	let lastRequested: { ms: number; rev: number; w: number; h: number; interactive: boolean } | null =
		null;

	function invalidateRequests(): void {
		requestEpoch += 1;
		queued = null;
		lastRequested = null;
	}

	async function drain(
		firstMs: number,
		firstRequestId: number,
		firstReason: PreviewRequestReason,
	): Promise<void> {
		inFlight = true;
		noteRenderRequested();
		let target: { ms: number; reason: PreviewRequestReason } | null = {
			ms: firstMs,
			reason: firstReason,
		};
		let pendingRequestId: number | null = firstRequestId;
		try {
			while (target !== null) {
				activeTimeMs = target.ms;
				const startedEpoch = requestEpoch;
				const requestId = pendingRequestId ?? nextPreviewRequestId();
				pendingRequestId = null;
				const reason = target.reason;
				const targetMs = target.ms;
				// Each issued request can be cancelled at most once (by a newer
				// target queued while it runs); re-arm that per request here.
				cancelSent = false;
				const issuedAt = performance.now();
				// D1: shell-only trace — what was asked, with the ID Rust echoes.
				if (isNativeShell()) {
					pvLog(`req=${requestId} rev=${NATIVE_BUILD_REV} reason=${reason} request t=${targetMs}ms`);
				}
				let image: NativePreviewImage | null = null;
				try {
					image = await deps.requestFrame(targetMs, { reqId: requestId, reason });
					noteRenderCompleted();
					if (reason !== "transport") notePausedStill();
				} catch (err) {
					// A superseded render is the coordinator working as designed
					// (a newer request won) — drop it silently and let the
					// queued/newer target proceed. Tauri rejections arrive as
					// either an `Error` or a raw string, so check both.
					const message =
						err instanceof Error ? err.message : typeof err === "string" ? err : "";
					if (
						message.includes(SUPERSEDED_RENDER_MESSAGE) ||
						(startedEpoch !== requestEpoch && queued === null)
					) {
						if (isNativeShell()) {
							pvLog(`req=${requestId} reason=${reason} superseded (newer request won)`);
						}
						target = queued;
						queued = null;
						continue;
					}
				// I.3 — surface it rather than swallowing it, and stop instead of
				// spinning on a pipe that is rejecting every call. The dedup
				// watermark is cleared so a later identical request retries
				// instead of being skipped as "already rendered".
				noteFailed(message || "native preview frame request failed");
				if (isNativeShell()) {
					pvWarn(`req=${requestId} reason=${reason} FAILED age=${Math.round(performance.now() - issuedAt)}ms`, err);
				}
				lastRequested = null;
				// PLAY-001B: a failed render never landed, so it must not leave
				// the paused-sequence watermark consumed — the duplicate final
				// tick (same sequence) has to be able to re-request the frame.
				lastPausedSequence = null;
				deps.onError?.(err);
				deps.onRequestFailed?.({ reason, ms: targetMs });
				break;
				}
				if (startedEpoch !== requestEpoch) {
					if (isNativeShell()) {
						pvLog(`req=${requestId} reason=${reason} stale-dropped (epoch ${startedEpoch}→${requestEpoch}) age=${Math.round(performance.now() - issuedAt)}ms`);
					}
					target = queued;
					queued = null;
					continue;
				}
				// A request can outlive Play, a newer scrub, preview off, or teardown.
				// Check all of those AT PUBLISH TIME: the `await` above lets any of
				// them slip in between, and publishing then would repaint a stale
				// frame over live playback or a released monitor.
				const ageMs = Math.round(performance.now() - issuedAt);
				const publishable =
					image && deps.isEnabled() && !(deps.isPlaying?.() ?? false);
			if (isNativeShell()) {
				const projRev = image && typeof (image as { revision?: unknown }).revision === "number"
					? ` projrev=${(image as { revision?: number }).revision}`
					: " projrev=-";
				pvLog(
					`req=${requestId} reason=${reason} done age=${ageMs}ms` +
						projRev +
						(image ? ` ${image.width}x${image.height} skipped=${(image.skipped_sources ?? []).length}` : " null") +
						(publishable ? " PUBLISHED" : " suppressed") +
						(image && !deps.isEnabled() ? " (disabled mid-flight)" : "") +
						(image && (deps.isPlaying?.() ?? false) ? " (playing took over)" : ""),
				);
			}
				if (publishable && !(image as NativePreviewImage).native_presented) deps.publish(image as NativePreviewImage);
				target = queued;
				queued = null;
			}
		} finally {
			// Clear the queue even on the error path: a target captured before a
			// failure must not be resurrected by the next call.
			queued = null;
			activeTimeMs = null;
			inFlight = false;
		}
	}

	/**
	 * Request a frame at `timeMs`, coalescing with anything in flight.
	 *
	 * A plain closure rather than a method so the returned object can be
	 * destructured or passed as a callback without losing its receiver.
	 *
	 * PREVIEW_FIX 2.1/2.3 — split "mark stale" from "cancel computation".
	 * Seeks (new timeline position) keep `hardCancel: true`: the in-flight
	 * frame is for the wrong time, so supersede it. Content revisions at the
	 * SAME time pass `hardCancel: false`: the in-flight render finishes
	 * against its immutable snapshot. Same-position drag/revision requests
	 * can present that intermediate frame and then render the latest value.
	 * Seeks and transport changes still invalidate the earlier epoch.
	 */
	function refreshAt(timeMs: number, opts?: PreviewRefreshOpts): boolean {
		const reason: PreviewRequestReason = opts?.reason ?? "seek";
		// Two cheap gates. Without the enabled check the scrub would render frames
		// the user switched off; without the installed check it would render into
		// a mirror that is gone.
		if (!deps.isEnabled() || !deps.isInstalled()) {
			if (isNativeShell()) {
				pvLog(`reason=${reason} ignored t=${timeMs}ms (enabled=${deps.isEnabled()} installed=${deps.isInstalled()})`);
			}
			return false;
		}
		// Play owns pixels through the live stream. Invalidate a paused request
		// before leaving, so its late response cannot overwrite live playback.
		if (deps.isPlaying?.() ?? false) {
			if (isNativeShell()) {
				pvLog(`reason=${reason} invalidated t=${timeMs}ms (playing took pixels)`);
			}
			invalidateRequests();
			return false;
		}
		// A matte revision must exist on disk before a render resolves it. While
		// staging is in flight, drop the request without touching the epoch: the
		// stager refreshes the monitor once its pass settles.
		if (deps.isReady && !deps.isReady()) {
			if (isNativeShell()) {
				pvLog(`reason=${reason} deferred t=${timeMs}ms (matte staging in flight)`);
			}
			return false;
		}
		// Latest-value dedup, checked BEFORE the epoch bump below: while idle,
		// an identical (playhead, revision, output size, quality) request
		// renders identical pixels. Queued/in-flight targets always proceed —
		// only a settled, already-rendered state is skipped.
		//
		// `interactive` is part of the key because a gesture intermediate
		// (reason "drag") renders at interactive resolution while the trailing
		// refresh (reason "revision") renders full quality: skipping the
		// sharper frame for having the same revision would leave the released
		// slider value permanently soft.
		const rev = opts?.rev ?? 0;
		const interactive = opts?.reason === "drag";
		const outSize = deps.outputSize?.() ?? null;
		const w = outSize?.width ?? 0;
		const h = outSize?.height ?? 0;
		if (
			!inFlight &&
			rev > 0 &&
			lastRequested !== null &&
			lastRequested.ms === timeMs &&
			lastRequested.rev === rev &&
			lastRequested.w === w &&
			lastRequested.h === h &&
			lastRequested.interactive === interactive
		) {
			if (isNativeShell()) {
				pvLog(`reason=${reason} dedup-skipped t=${timeMs}ms rev=${rev} (already rendered while idle)`);
			}
			// Already rendered for identical state: served, so callers may
			// consume their dedup watermark.
			return true;
		}
		// Same-position content edits can arrive faster than a raster
		// completes. Present the in-flight frame, then render the newest
		// queued value so a continuous drag can show intermediate results.
		if (
			inFlight &&
			opts?.hardCancel === false &&
			(reason === "drag" || reason === "revision") &&
			activeTimeMs === timeMs &&
			(queued === null || queued.ms === timeMs)
		) {
			lastRequested = rev > 0 ? { ms: timeMs, rev, w, h, interactive } : null;
			queued = { ms: timeMs, reason };
			return true;
		}

		// Every accepted target is its own epoch. A later Play, scrub, refresh,
		// or disable invalidates earlier responses before they can publish.
		invalidateRequests();
		lastRequested = rev > 0 ? { ms: timeMs, rev, w, h, interactive } : null;

		if (inFlight) {
			// Latest wins: drop the intermediate position this call replaced.
			const replaced = queued;
			queued = { ms: timeMs, reason };
			if (isNativeShell()) {
				pvLog(
					`reason=${reason} coalesced t=${timeMs}ms` +
						(replaced ? ` (dropped intermediate t=${replaced.ms}ms)` : " (queued behind in-flight)"),
				);
			}
			// Cancel the in-flight render ONCE per queued wait, but only for
			// hard-cancel callers (seeks): the bump makes it reject benignly
			// so the newest target starts now instead of after a slow decode
			// settles. Revision refreshes leave it running — see above.
			const hardCancel = opts?.hardCancel ?? true;
			if (hardCancel && !cancelSent) {
				cancelSent = true;
				if (isNativeShell()) {
					pvLog(`reason=${reason} cancel-in-flight fired for t=${timeMs}ms`);
				}
				deps.cancelInFlight?.();
			}
			return true;
		}
		void drain(timeMs, nextPreviewRequestId(), reason);
		return true;
	}

	return {
		refreshAt,

		noteTransport(
			transport: NativePlaybackTransport,
			playPending = false,
		): void {
			// While playing the stream is authoritative and already delivering; an
			// on-demand request would render the same pixels twice. Invalidate
			// any paused request so a late response cannot overwrite the stream.
			// A failed subscription is also retried here, once per transition, so
			// playback itself restores live delivery instead of leaving it silent.
			if (transport.playing || playPending) {
				if (isNativeShell()) {
					if (playPending && !transport.playing) {
						pvLog(
							`transport play pending seq=${transport.sequence} playhead=${transport.playhead_ms}ms (preroll owns pixels, scrub idle)`,
						);
					} else {
						// HEARTBEAT, NOT A TRACE. This line used to print on
						// every transport tick — 30-60 times a second during
						// playback. In the dev build every console.log is
						// forwarded to the browser by the Next dev overlay,
						// and the WebView2 UI thread is the same thread that
						// must acknowledge the shared-buffer presentation post.
						// The flood made that ack miss its deadline, the sink
						// latched the PNG fallback, and the trace became the
						// stutter it was meant to diagnose. One line per
						// second still shows the playhead advancing.
						pvLogThrottled(
							`transport-playing-${transport.sequence}`,
							1000,
							`transport playing seq=${transport.sequence} playhead=${transport.playhead_ms}ms (stream owns pixels, scrub idle)`,
						);
					}
				}
				invalidateRequests();
				lastPausedSequence = null;
				if (lastStreamRetrySequence !== transport.sequence) {
					lastStreamRetrySequence = transport.sequence;
					deps.retryStream?.();
				}
				return;
			}
			if (
				typeof transport.sequence === "number" &&
				transport.sequence === lastPausedSequence
			) {
				if (isNativeShell()) {
					pvLog(`transport paused seq=${transport.sequence} dedup-skipped (already requested for this transition)`);
				}
				return;
			}
			if (isNativeShell()) {
				pvLog(`transport paused seq=${transport.sequence} playhead=${transport.playhead_ms}ms → on-demand request`);
			}
			// PLAY-001B: consume the watermark ONLY when the refresh is
			// accepted. A gate drop (lagging isPlaying mirror, matte staging,
			// disabled) leaves the sequence unserved so the duplicate final
			// tick — or the bounded failure retry — can still land the frame
			// instead of the monitor parking on the previous frame forever.
			if (refreshAt(transport.playhead_ms, { reason: "transport" })) {
				lastPausedSequence = transport.sequence ?? null;
			}
		},

		refreshNow(opts?: PreviewRefreshOpts): void {
			if (deps.isPlaying?.() ?? false) return;
			refreshAt(opts?.timeMs ?? deps.playheadMs(), { ...opts, reason: opts?.reason ?? "manual" });
		},

		isBusy: () => inFlight,
	};
}

let lastErrorLoggedAt = 0;
let lastErrorMessage = "";

/**
 * The production scrubber. Every dependency is the real one, so outside the
 * Tauri shell `isEnabled()` is false and this is inert.
 */
export const nativePreviewScrubber: NativePreviewScrubber =
	createNativePreviewScrubber({
		requestFrame: (timeMs, meta) => requestNativeFrame(timeMs, 0, 0, meta),
		publish: publishNativePreviewImage,
		isEnabled: isNativePreviewEnabled,
		isInstalled: isNativePreviewInstalled,
		isReady: () => !isMatteStagingPending(),
		playheadMs: () => livePlayheadRef.current,
		isPlaying: () => getNativeTransport()?.playing ?? false,
		retryStream: retryNativePreviewStream,
		onError: (err) => {
			const msg = err instanceof Error ? err.message : String(err);
			const now = performance.now();
			const frameUnavailable = msg.includes("NATIVE_PREVIEW_NOT_PRESENTED") || msg.includes("DecodeError");
			// Scrubbing changes timestamps on each request. Rate-limit these
			// expected failures even when the message changes on every frame.
			if (frameUnavailable && now - lastErrorLoggedAt < 1000) return;
			if (now - lastErrorLoggedAt >= 1000 || msg !== lastErrorMessage) {
				lastErrorLoggedAt = now;
				lastErrorMessage = msg;
				if (frameUnavailable) {
					// A missing frame must not open the development error overlay
					// over the native monitor during a scrub.
					console.warn("[octavius] native preview frame was unavailable", err);
				} else {
					console.error("[octavius] native preview scrub failed", err);
				}
			}
		},
		cancelInFlight: cancelInFlightNativePreviewRender,
		outputSize: getNativePreviewDisplaySize,
		// Bounded recovery lives in the revision module (the timer owner).
		// Dynamic import: the static edge stays revision → scrub (this
		// module never statically imports the revision module), and the
		// failure path degrades to log-only if the import ever fails.
		onRequestFailed: (failed) => {
			if (!isNativeShell()) return;
			void import("./native-preview-revision").then(
				(revision) => revision.noteNativePreviewRequestFailed(failed.reason, failed.ms),
				() => {},
			);
		},
	});

/** Request a frame at the current authoritative playhead. */
export function refreshNativePreviewNow(opts?: PreviewRefreshOpts): void {
	nativePreviewScrubber.refreshNow(opts);
}

/**
 * React to an applied native transport snapshot.
 *
 * Called from the one place a transport is applied (`applyNativeTransport`), so
 * it covers every route into a paused state — command, seek, step, or the clock's
 * own final tick — without a second subscription.
 */
export function noteNativePreviewTransport(
	transport: NativePlaybackTransport,
	playPending = false,
): void {
	nativePreviewScrubber.noteTransport(transport, playPending);
}
