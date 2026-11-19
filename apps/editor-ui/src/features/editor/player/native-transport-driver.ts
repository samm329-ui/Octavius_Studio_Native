/**
 * player/native-transport-driver.ts
 *
 * W7.1 / GATE 1.2 — makes the Rust playback engine the desktop editor's
 * transport authority.
 *
 * WHAT CHANGES, AND WHAT DOES NOT
 * -------------------------------
 * The web editor already treats the *media element* — not Remotion's internal
 * frame clock — as the playhead authority (`use-timeline-events.ts` reads
 * `getLivePlayheadMs()` "so the timeline can't outrun decode"). This driver is
 * the same architectural move one level up: the *native engine* becomes the
 * authority, and the Composition tree keeps rendering from `livePlayheadRef`.
 *
 * So the integration is ADDITIVE, not a replacement:
 *   - the existing store dispatch and `ref.play()` / `ref.pause()` still run, so
 *     the pixels keep coming from the same place they always did;
 *   - the native command additionally puts the Rust clock in charge;
 *   - the tick then publishes the playhead through `pushNativePlayhead`, and the
 *     web drivers stand down via the authority latch in `live-playhead.ts`.
 *
 * That leaves exactly ONE playhead clock at any instant (I.1). The latch is
 * event-driven — it follows the transport's own `playing` flag — so there is no
 * timer and no polling.
 *
 * WHY THIS CANNOT BREAK THE WEB EDITOR
 * ------------------------------------
 * `installNativeTransportDriver()` is a no-op outside the Tauri shell, the latch
 * defaults to off, and the router resolves to `null` when `invoke` is absent.
 * Every effect is gated on a native transport snapshot actually arriving.
 *
 * ARGUMENT NAMING (easy to get wrong)
 * -----------------------------------
 * Tauri 2 renames command arguments to **camelCase** by default
 * (`tauri-macros` `ArgumentCase::Camel`), so a Rust `time_ms: f64` parameter must
 * be sent as `{ timeMs }` — not `{ time_ms }`. These commands had never been
 * called from JS before this driver, so the convention had never been exercised.
 */

import { invokeNative, isNativeShell, type UnlistenFn } from "../bridge/native-event-bridge";
import { pvLog } from "../bridge/preview-diag";
import { recordExecution, reviseExecution } from "./native-execution-proof";
import { engineStore } from "../engine/engine-core";
import { setPlaying } from "../engine/commands";
import {
	installNativeTransport,
	subscribeNativeTransport,
	uninstallNativeTransport,
	type NativePlaybackTransport,
} from "./native-transport";
import { NATIVE_BUILD_REV } from "./native-preview";
import {
	installNativePlayheadClock,
	pushNativePlayhead,
	setNativePlayheadAuthority,
	uninstallNativePlayheadClock,
} from "./live-playhead";
import { noteNativePreviewTransport } from "./native-preview-scrub";
import {
	adoptTransportAnchor,
	installNativeAnchor,
	uninstallNativeAnchor,
} from "./native-playhead-anchor";
import {
	beginNativeSeekSession,
	finishNativeSeekSession,
	isNativeSeekSessionActive,
	isNativeSeekSuppressing,
	noteNativeSeekTarget,
	__resetNativeSeekSessionForTests,
} from "./native-seek-session";
import { dispatchEditorCommand } from "../bridge/dispatch-facade";
import { isPreviewModeActive } from "../preview-mode";
import {
  applyHistoricalTransportIntent,
  getHistoricalTransportSnapshot,
} from "./historical-transport";

/** The injectable IPC entry point, so the router is testable without Tauri. */
export type NativeInvoke = <T>(
	command: string,
	args?: Record<string, unknown>,
) => Promise<T> | null;

/**
 * Where a seek was initiated. Recorded on the intent, forwarded to the native
 * command, and logged on both sides so a "click stopped playback" report can
 * prove whether the pause came from a ruler click, a drag scrub, or a stale
 * deferred seek — instead of every seek looking identical in the logs.
 */
export type NativeSeekOrigin =
	| "ruler"
	| "rulerClick"
	| "rulerDrag"
	| "playheadDrag"
	| "seekBarDrag"
	| "timelineRuler"
	| "timelineClick"
	| "unknown";

/**
 * Routes transport intents to the native engine.
 *
 * Pure with respect to app state — it only issues commands and returns the
 * resulting transport. Applying the result is the installer's job.
 */
export interface NativeTransportRouter {
	play(): Promise<NativePlaybackTransport | null>;
	pause(): Promise<NativePlaybackTransport | null>;
	toggle(currentlyPlaying: boolean): Promise<NativePlaybackTransport | null>;
	seek(timeMs: number, origin?: NativeSeekOrigin): Promise<NativePlaybackTransport | null>;
	stepFrames(frames: number): Promise<NativePlaybackTransport | null>;
	/** Stop: pause + rewind to 0 (no stop button exists yet; API-ready). */
	stop(): Promise<NativePlaybackTransport | null>;
	/** Preview speed; clamped natively to 0.1–4 like the TS reducer. */
	setRate(rate: number): Promise<NativePlaybackTransport | null>;
	/** Mark-in/out loop; transport-local, never mirrored into the project. */
	setLoop(enabled: boolean, inMs: number, outMs: number): Promise<NativePlaybackTransport | null>;
	/** Read the current transport (hydration / polling fallback). */
	getTransport(): Promise<NativePlaybackTransport | null>;
	/**
	 * Push externally-asserted store truth into the native clock so the two
	 * cannot diverge (used after local undo/redo/load, which rewrite
	 * playhead/history outside the transport commands).
	 */
	syncFromStore(playheadMs: number, playing: boolean, rate: number): Promise<NativePlaybackTransport | null>;
}

/**
 * Build the router over an injectable `invoke`.
 *
 * Every method resolves to `null` when `invoke` returns `null` (i.e. not in the
 * native shell), which is the caller's signal to leave the web path in charge.
 *
 * The command strings are written as **literals** on purpose: the bridge-wiring
 * gate scans source text for `invoke("<command>")`, so routing them through a
 * constants map would make the tripwire blind to this surface.
 */
export function createNativeTransportRouter(invoke: NativeInvoke): NativeTransportRouter {
	const settle = (
		pending: Promise<NativePlaybackTransport> | null,
	): Promise<NativePlaybackTransport | null> => pending ?? Promise.resolve(null);

	return {
		play: () => settle(invoke<NativePlaybackTransport>("octavius_playback_play")),

		pause: () => settle(invoke<NativePlaybackTransport>("octavius_playback_pause")),

		toggle: (currentlyPlaying: boolean) =>
			settle(
				currentlyPlaying
					? invoke<NativePlaybackTransport>("octavius_playback_pause")
					: invoke<NativePlaybackTransport>("octavius_playback_play"),
			),

	// `time_ms` on the Rust side; Tauri expects camelCase from JS.
	// `origin` is omitted (not `undefined`) when absent so the wire shape
	// for legacy callers is bit-identical to before.
	seek: (timeMs: number, origin?: NativeSeekOrigin) =>
		settle(
			invoke<NativePlaybackTransport>(
				"octavius_playback_seek",
				origin === undefined ? { timeMs } : { timeMs, origin },
			),
		),

		// The native step is ±1 frame, so a multi-frame step is that many steps.
		// In practice `frames` is ±1 (arrow keys); the loop keeps the result
		// exact rather than approximating it with a seek.
		stepFrames: async (frames: number) => {
			const direction = frames < 0 ? -1 : 1;
			let last: NativePlaybackTransport | null = null;
			for (let i = 0; i < Math.abs(frames); i += 1) {
				const pending = invoke<NativePlaybackTransport>("octavius_playback_step_frame", {
					direction,
				});
				if (!pending) return null;
				last = await pending;
			}
			return last;
		},

		stop: () => settle(invoke<NativePlaybackTransport>("octavius_playback_stop")),

		// `rate: f64` needs no renaming (single word).
		setRate: (rate: number) =>
			settle(invoke<NativePlaybackTransport>("octavius_playback_set_rate", { rate })),

		// `in_ms`/`out_ms` on the Rust side; Tauri expects camelCase from JS.
		setLoop: (enabled: boolean, inMs: number, outMs: number) =>
			settle(
				invoke<NativePlaybackTransport>("octavius_playback_set_loop", {
					enabled,
					inMs,
					outMs,
				}),
			),

		getTransport: () =>
			settle(invoke<NativePlaybackTransport>("octavius_playback_get_transport")),

		// `playhead_ms` on the Rust side; `playing`/`rate` need no renaming.
		syncFromStore: (playheadMs: number, playing: boolean, rate: number) =>
			settle(
				invoke<NativePlaybackTransport>("octavius_playback_sync_from_store", {
					playheadMs,
					playing,
					rate,
				}),
			),
	};
}

/** The router bound to the real IPC entry point. */
export const nativeTransportRouter: NativeTransportRouter =
	createNativeTransportRouter(invokeNative);

// ---------------------------------------------------------------------------
// Installation
// ---------------------------------------------------------------------------

let installed = false;
let unlistenTick: UnlistenFn | null = null;
let unsubscribeAuthority: (() => void) | null = null;
/** Highest transport sequence applied to authority/playhead/store. */
let appliedTransportSequence: number | null = null;
/** Last applied playhead sample, for same-sequence monotonic ordering. */
let lastAppliedPlayheadMs = 0;
let lastAppliedPlaying = false;
let lastAppliedLoop: { enabled: boolean; inMs: number; outMs: number } | null =
	null;
// Rust keeps `playing=false` while it renders the start frame for PR2
// preroll. The paused-frame scrubber must not interpret that short accepted
// Play window as a real pause and issue a competing still render.
let nativePlayPending = false;

export function isNativeTransportPlayPending(): boolean {
	return nativePlayPending;
}

function transportSequence(t: NativePlaybackTransport): number | null {
	return typeof t.sequence === "number" && Number.isFinite(t.sequence) ? t.sequence : null;
}

/** Where an applied transport snapshot came from. */
export type NativeTransportSource = "command" | "event";

/**
 * Apply a native transport snapshot as the authoritative state.
 *
 * `playing` decides the latch: a tick only arrives while the Rust transport is
 * playing, so "Rust is playing" and "Rust owns the playhead" are the same fact.
 * When Rust pauses, the final snapshot carries `playing: false` and the latch
 * releases, handing the playhead back to the web drivers.
 *
 * Sequenced snapshots are ordered across the response and event paths. A tick
 * or response older than the newest applied transition is stale and must not
 * move authority, the playhead, the store, or the scrub trigger backward.
 *
 * While a native seek session is active, event ticks are suppressed outright:
 * they describe the pre-drag clock and would snap the playhead back under the
 * pointer. Command responses still apply — they carry the seek's own newer
 * sequence, which is exactly the authoritative answer the drag is waiting for.
 */
export function applyNativeTransport(
	t: NativePlaybackTransport,
	source: NativeTransportSource = "command",
): boolean {
	if (source === "event" && isNativeSeekSuppressing()) {
		recordExecution("timeline.transport", "native", "stale-tick-suppressed-while-seeking");
		return false;
	}
	const sequence = transportSequence(t);
	let sequenceAdvanced = false;
	if (sequence !== null) {
		if (appliedTransportSequence !== null && sequence < appliedTransportSequence) {
			return false;
		}
		// Same-sequence samples share one transition, so the playhead must be
		// monotonic while playing: a late/duplicate tick must not move the
		// authoritative playhead backward. Loop wraps (loop_out → loop_in)
		// are the one legitimate decrease.
		const isNewTransition =
			appliedTransportSequence === null || sequence > appliedTransportSequence;
		if (isNewTransition) sequenceAdvanced = true;
		if (!isNewTransition && t.playing && lastAppliedPlaying) {
			const loop = lastAppliedLoop;
			const loopWrap =
				loop?.enabled === true &&
				Math.abs(lastAppliedPlayheadMs - loop.outMs) < 50 &&
				Math.abs(t.playhead_ms - loop.inMs) < 50;
			if (!loopWrap && t.playhead_ms < lastAppliedPlayheadMs - 1.0) {
				return false;
			}
		}
		appliedTransportSequence = sequence;
	}
	// A paused native frame sitting in the mirror would cover the live web
	// video for the whole of playback when the Rust stream delivers nothing.
	// That was the old reason to drop it on the transition into playing — but
	// the shell has no web video underneath (the native raster is the sole
	// program-monitor pixels), so clearing paints "waiting"/black for the
	// whole worker spin-up (hundreds of ms per frame) instead. The last valid
	// frame now stays until the stream's first publication replaces it; a
	// dead stream keeps stale pixels plus the worker's issue-streak warnings
	// rather than an indefinite black monitor.
	const wasPlaying = lastAppliedPlaying;
	// Outcome record for the intent logged in `driveNativeTransport`: without
	// this, the log shows what was ASKED (play/pause/seek) but never what
	// LANDED — the exact gap behind "button says paused, playhead keeps
	// moving". Gated on new transitions (ticks share a sequence), so steady
	// playback costs one line per transition, not ~30/sec.
	const transitioned =
		sequenceAdvanced || sequence === null || t.playing !== wasPlaying;
	if (isNativeShell() && transitioned) {
		pvLog(
			`transport applied src=${source} seq=${sequence ?? "-"} playing=${t.playing} playhead=${t.playhead_ms}ms`,
		);
	}
	lastAppliedPlayheadMs = t.playhead_ms;
	lastAppliedPlaying = t.playing;
	lastAppliedLoop = {
		enabled: t.loop_enabled,
		inMs: t.loop_in_ms,
		outMs: t.loop_out_ms,
	};
	if (t.playing) nativePlayPending = false;
	adoptTransportAnchor({
		sequence: sequence ?? 0,
		anchor_playhead_ms: t.playhead_ms,
		anchor_epoch_ms: 0,
		playback_rate: t.playback_rate,
		playing: t.playing,
	});
	setNativePlayheadAuthority(t.playing);
	pushNativePlayhead(t.playhead_ms);
	// A tick only carries motion; re-dispatching an unchanged `playing` flag
	// ~30x/sec wakes every store subscriber for no state change. Transitions
	// (and the first application) still dispatch.
	if (t.playing !== wasPlaying) {
		void dispatchEditorCommand(setPlaying(t.playing), { skipHistory: true });
	}
	// The frame stream is silent while paused, so the monitor would otherwise sit
	// on the last frame of the last playing moment. `noteNativePreviewTransport`
	// refreshes it on demand, and its trigger is exactly "not playing" — so pause,
	// seek-while-paused and step-while-paused are all covered by this one call,
	// whether the snapshot came from a command response or the clock's final tick.
	noteNativePreviewTransport(t, nativePlayPending);
	return true;
}

/**
 * Adopt a command's returned transport immediately, so a play/pause/seek lands
 * without waiting up to one tick (~16 ms) for the clock to report it.
 *
 * Returns the settled transport — `null` when the command could not be issued
 * (`invoke` absent, so the router resolved `null`) or when it failed. Callers
 * that report their own surface use this to record the OUTCOME rather than the
 * intent; see `reviseExecution`.
 *
 * `timeline.transport` is corrected here, because this is the only place that
 * knows whether the dispatch actually happened. `driveNativeTransport` records
 * `native` when the intent is issued — which is a *decision*, not a fact about
 * execution, and an IPC rejection (the `SET_PLAYER_REF` class) arrives after it.
 * Without this correction the readout reports `native` for a transport that
 * never moved, which is the same false green as a rendered frame that silently
 * skipped its media.
 */
function adoptResponse(
	pending: Promise<NativePlaybackTransport | null>,
	onError?: (err: unknown) => void,
): Promise<NativePlaybackTransport | null> {
	return pending
		.then((t) => {
			if (t) {
				applyNativeTransport(t);
			} else {
				// The router resolves `null` when `invoke` is unavailable: nothing
				// was sent, so the web path is what actually drove this gesture.
				reviseExecution("timeline.transport", "typescript", "native-invoke-unavailable");
			}
			return t;
		})
		.catch((err) => {
			// I.3: never pretend it worked. Surface the failure and leave the web
			// path in charge rather than silently claiming native playback — and
			// correct the proof record, which was written when the intent was
			// issued and would otherwise still read `native`.
			reviseExecution("timeline.transport", "typescript", "native-dispatch-failed");
			onError?.(err);
			return null;
		});
}

/**
 * Push the TS store's transport truth into the native clock. Called after
 * operations that rewrite playhead/history outside the transport commands
 * (local undo/redo, project load) so the clock cannot keep stale truth.
 * Fire-and-forget with failures reported (Lock 7); off-shell a no-op.
 */
export function syncStoreTruthToNativeClock(): void {
	if (!installed) return;
	const state = engineStore.getState();
	const playheadMs = state.ui?.playheadTime ?? 0;
	const playing = state.ui?.isPlaying ?? false;
	const rate = state.ui?.playbackRate ?? 1;
	void nativeTransportRouter
		.syncFromStore(playheadMs, playing, rate)
		.then((t) => {
			if (t) applyNativeTransport(t);
		})
		.catch(reportTransportError);
}

/**
 * Route a transport intent to the native engine (if we are in the shell).
 *
 * Returns the settled transport, or `null` when no native transport came back
 * (not installed, `invoke` unavailable, or the command failed). Callers that
 * report their own surface should await it so their verdict reflects the
 * OUTCOME — see `reviseExecution`. Callers that only care that the intent was
 * routed may ignore it.
 */
export function driveNativeTransport(
	intent:
		| { type: "play" }
		| { type: "pause" }
		| { type: "toggle"; currentlyPlaying: boolean }
		| { type: "seek"; timeMs: number; origin?: NativeSeekOrigin }
		| { type: "stepFrames"; frames: number }
		| { type: "rate"; rate: number }
		// Added for the `loop` AI tool / `/loop`: the native clock owns looping,
		// so a store-only work area never actually looped in the shell.
		| { type: "loop"; enabled: boolean; inMs: number; outMs: number },
): Promise<NativePlaybackTransport | null> {
	// Historical preview owns an independent transport. No play/seek/step may
	// reach the live clock, store playhead or audio session while it is active.
	if (isPreviewModeActive()) {
		const next = applyHistoricalTransportIntent(intent);
		const current = next ?? getHistoricalTransportSnapshot();
		if (!current) return Promise.resolve(null);
		return Promise.resolve({
			sequence: current.sequence,
			playing: current.playing,
			playhead_ms: current.playhead_ms,
			playback_rate: current.playback_rate,
			loop_enabled: current.loop_enabled,
			loop_in_ms: current.loop_in_ms,
			loop_out_ms: current.loop_out_ms,
		});
	}
	// Fix 7 — report the decision this function just made. Purely observational:
	// the `return` below is unchanged, and nothing here can flip it. This is the
	// ATTEMPT; `adoptResponse` corrects it to the outcome if the dispatch fails.
	// One paste shows whether the gesture ever reached the driver and with what
	// target (seek time, step count, rate). Shell-only so the browser is quiet.
	if (isNativeShell()) {
		const detail =
			intent.type === "seek"
				? ` timeMs=${intent.timeMs} origin=${intent.origin ?? "unknown"}`
				: intent.type === "stepFrames" ? ` frames=${intent.frames}`
			: intent.type === "rate" ? ` rate=${intent.rate}`
			: intent.type === "loop" ? ` in=${intent.inMs} out=${intent.outMs}`
			: intent.type === "toggle" ? ` currentlyPlaying=${intent.currentlyPlaying}`
			: "";
		pvLog(
			`transport intent=${intent.type}${detail} rev=${NATIVE_BUILD_REV} installed=${installed}`,
		);
	}
	if (!installed) {
		recordExecution(
			"timeline.transport",
			"typescript",
			isNativeShell() ? "driver-not-installed" : "not-in-shell",
		);
		return Promise.resolve(null);
	}
	const startsPlayback =
		intent.type === "play" ||
		(intent.type === "toggle" && !intent.currentlyPlaying);
	const abandonsPendingPlay =
		intent.type === "pause" ||
		(intent.type === "toggle" && intent.currentlyPlaying) ||
		intent.type === "seek" ||
		intent.type === "stepFrames";
	if (startsPlayback) nativePlayPending = true;
	else if (abandonsPendingPlay) nativePlayPending = false;
	recordExecution("timeline.transport", "native", `intent:${intent.type}`);

	const route = (): Promise<NativePlaybackTransport | null> => {
		switch (intent.type) {
			case "play":
				return nativeTransportRouter.play();
			case "pause":
				return nativeTransportRouter.pause();
			case "toggle":
				return nativeTransportRouter.toggle(intent.currentlyPlaying);
			case "seek":
				return nativeTransportRouter.seek(intent.timeMs, intent.origin);
			case "stepFrames":
				return nativeTransportRouter.stepFrames(intent.frames);
			case "rate":
				return nativeTransportRouter.setRate(intent.rate);
			case "loop":
				return nativeTransportRouter.setLoop(
					intent.enabled,
					intent.inMs,
					intent.outMs,
				);
		}
		// Unreachable: `intent.type` is a closed union and every member returns.
		return Promise.resolve(null);
	};

	return adoptResponse(route(), reportTransportError).then((t) => {
		// A paused response is expected while preroll is rendering. Only a
		// missing/failed dispatch releases the pending intent; the first
		// authoritative playing event clears it in applyNativeTransport.
		if (startsPlayback && !t) nativePlayPending = false;
		return t;
	});
}

function reportTransportError(err: unknown): void {
	console.error("[octavius] native transport command failed; staying on the web path", err);
}

// ---------------------------------------------------------------------------
// Seek sessions — PLAYING / PAUSED / SEEKING (Phase 3)
// ---------------------------------------------------------------------------

/**
 * Begin a drag-seek gesture. Captures whether playback was active so the
 * release can resume exactly that state — `transport_seek` pauses by design,
 * and without this the drag would strand a playing timeline in pause.
 *
 * Idempotent: the first begin wins until `finishNativeSeek`.
 */
export function beginNativeSeek(): void {
	if (isNativeSeekSessionActive()) return;
	beginNativeSeekSession({
		resumeAfterSeek: engineStore.getState().ui?.isPlaying ?? false,
		native: installed,
	});
}

/** Record the latest drag target for the release commit. */
export function noteNativeSeek(): void {
	const playheadMs = engineStore.getState().ui?.playheadTime ?? 0;
	noteNativeSeekTarget(playheadMs);
}

/**
 * End the gesture. Returns the last noted target and whether to resume
 * playback. The caller performs the final seek + conditional play so the
 * web player, store, and audio legs stay with the gesture owner.
 */
export function finishNativeSeek(): { targetMs: number | null; resume: boolean } {
	const session = finishNativeSeekSession();
	return { targetMs: session?.targetMs ?? null, resume: session?.resumeAfterSeek ?? false };
}

/** True while a drag-seek gesture is in flight. */
export function isNativeSeeking(): boolean {
	return isNativeSeekSessionActive();
}

/** Test-only reset for gesture state. */
export function __resetNativeSeekForTests(): void {
	__resetNativeSeekSessionForTests();
}

/**
 * Subscribe the shell's playback clock and take ownership of the playhead.
 *
 * No-op outside the native shell. Returns a teardown that releases the latch, so
 * disabling the bridge restores the web path exactly (GATE 1 constraint f).
 */
export function installNativeTransportDriver(): () => void {
	if (installed) return uninstallNativeTransportDriver;
	if (!isNativeShell()) return () => {};

	installed = true;
	unlistenTick = installNativeTransport();
	unsubscribeAuthority = subscribeNativeTransport((t) => {
		applyNativeTransport(t, "event");
	});
	// Phase 6: also install the anchor surface so `livePlayheadRef` reads a
	// continuous value (anchor + rAF delta) instead of discrete tick samples.
	installNativeAnchor();
	// The rAF anchor clock derives visible motion locally, independent of how
	// often Rust emits `playback-tick`.
	installNativePlayheadClock();

	return uninstallNativeTransportDriver;
}

/** Release the clock, the latch, and the mirror. */
export function uninstallNativeTransportDriver(): void {
	if (!installed) return;
	__resetNativeSeekSessionForTests();
	installed = false;
	appliedTransportSequence = null;
	lastAppliedPlayheadMs = 0;
	lastAppliedPlaying = false;
	lastAppliedLoop = null;
	nativePlayPending = false;
	uninstallNativePlayheadClock();
	unsubscribeAuthority?.();
	unsubscribeAuthority = null;
	unlistenTick?.();
	unlistenTick = null;
	uninstallNativeTransport();
	uninstallNativeAnchor();
	setNativePlayheadAuthority(false);
}

/** True while the native clock owns the playhead. */
export function isNativeTransportDriving(): boolean {
	return installed;
}
