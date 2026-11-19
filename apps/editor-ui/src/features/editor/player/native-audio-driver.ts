/**
 * player/native-audio-driver.ts
 * ─────────────────────────────────────────────────────────────────────────────
 * Phase 9 wiring — drives the native audio SESSION alongside the video
 * transport so sound follows playhead, seek, pause and stop natively.
 *
 * DOUBLE-AUDIO INVARIANT (why no mute arbitration): each clip is playable
 * by at most one engine, and both engines fail closed on the other's
 * addressing. Blob/OPFS rows carry `blob:`/`asset://` sources the native
 * mixer cannot resolve against the filesystem (per-clip skip); native rows
 * carry filesystem paths the web fetch/OPFS path cannot play (silent).
 * So driving both transports plays each clip at most once. If a row ever
 * carries BOTH a live web source and a native path, that is a migration
 * bug: it is reported loudly here, never silently doubled.
 *
 * VOLUME/FADE OWNERSHIP: per-clip `details.volume` percent and
 * `fadeInMs`/`fadeOutMs` are baked into the mixed buffer at `load()` time
 * (see `audio_export.rs` snapshot semantics — the same source the export
 * path reads). This driver therefore never maps the slider onto the sink
 * master gain (that would double-apply). The `setVolume`/`setFade` legs
 * stay API-complete for explicit master control; no per-tick producer is
 * invented for them.
 *
 * FRESHNESS: the buffer is re-rendered lazily on play when the Lock 3
 * revision observed since the last load has advanced — content edits bump
 * it and emit `octavius://project-changed`, so the sink can never play a
 * stale mix without re-rendering first.
 */

import { isNativeShell } from "../bridge/native-event-bridge";
import { isPreviewModeActive } from "../preview-mode";
import { pvLog } from "../bridge/preview-diag";
import { nativeAudioTransport } from "../bridge/native-audio-transport";
import { getLastSeenNativeRevision } from "../bridge/native-revision-mirror";
import { engineStore } from "../engine/engine-core";
import { recordExecution, reviseExecution } from "./native-execution-proof";

export type NativeAudioIntent =
	| { type: "play" }
	| { type: "pause" }
	| { type: "seek"; timeMs: number }
	| { type: "stop" };

let installed = false;
let loadedRevision = -1;

/** Stale-play guard: a `play` intent is deferred behind `ensureFreshBuffer` */
let pendingPlayStale = false;

function reportAudioError(error: unknown): void {
	console.error(
		"[octavius] native audio command failed; no TypeScript DSP fallback exists",
		error,
	);
}

/** Whether `src` is the Tauri asset-protocol alias of a native file rather
 * than an independent web source. */
function isAssetProtocolAlias(src: unknown): boolean {
	return (
		typeof src === "string" &&
		(src.startsWith("http://asset.localhost/") ||
			src.startsWith("https://asset.localhost/") ||
			src.startsWith("asset://localhost/"))
	);
}

/** Loud double-coverage check: a clip carrying both a genuinely web-playable
 * source and a native path would play through both engines. Reports (Lock 7)
 * and returns true so the caller can stand the web engine down for that
 * gesture instead of doubling.
 */
export function hasDoubleCoveredClips(): boolean {
	const state = engineStore.getState();
	const clips = Object.values(state.clips ?? {});
	return clips.some((clip) => {
		const details = (clip as { details?: Record<string, unknown> }).details ?? {};
		const webSrc =
			["objectUrl", "previewUrl"].some(
				(key) => typeof details[key] === "string" && (details[key] as string).length > 0,
			) ||
			(typeof details["src"] === "string" &&
				(details["src"] as string).length > 0 &&
				!isAssetProtocolAlias(details["src"]));
		const nativePath =
			typeof details["nativePath"] === "string" &&
			(details["nativePath"] as string).length > 0;
		return webSrc && nativePath;
	});
}

/** Re-render the sink buffer when project truth has moved since the load. */
let pendingAudioLoad: Promise<boolean> | null = null;
let audioLoadCooldownUntilMs = 0;

async function ensureFreshBuffer(): Promise<boolean> {
	const currentRevision = getLastSeenNativeRevision();
	// `sessionIsActive` resolves null off-shell; if there's no session we
	// fall back to a buffer re-render.
	const sessionActive = await nativeAudioTransport.sessionIsActive().catch(() => null);
	if (
		loadedRevision === currentRevision &&
		loadedRevision !== -1 &&
		sessionActive
	) {
		return true;
	}
	if (pendingAudioLoad) {
		return pendingAudioLoad;
	}
	if (Date.now() < audioLoadCooldownUntilMs) {
		return Promise.resolve(false);
	}
	pendingAudioLoad = (async () => {
		try {
			// Empty string is the documented contract: the session create
			// resolves "" to the active project's assets dir.
			await nativeAudioTransport.sessionCreate("");
			loadedRevision = getLastSeenNativeRevision();
			audioLoadCooldownUntilMs = 0;
			return true;
		} catch (error: unknown) {
			reportAudioError(error);
			audioLoadCooldownUntilMs = Date.now() + 2000;
			return false;
		}
	})().finally(() => {
		pendingAudioLoad = null;
	});
	return pendingAudioLoad;
}

/** Route an audio-transport intent to the native session.
 *
 * Resolves to whether the native session ACCEPTED the gesture. Callers that
 * report their own surface should await it so their verdict reflects the
 * outcome rather than the intent — see `reviseExecution`.
 */
export function driveNativeAudio(intent: NativeAudioIntent): Promise<boolean> {
	// Historical preview owns its own transport; the live audio session must
	// not be played, paused or seeked by preview gestures.
	if (isPreviewModeActive()) return Promise.resolve(false);
	if (!installed) {
		recordExecution(
			"timeline.audio",
			"typescript",
			isNativeShell() ? "driver-not-installed" : "not-in-shell",
		);
		return Promise.resolve(false);
	}
	recordExecution("timeline.audio", "native", `intent:${intent.type}`);

	// The verdict is REVISED rather than re-recorded: one gesture is one
	// invocation, and re-recording would double-count it.
	const standDown = (reason: string): boolean => {
		reviseExecution("timeline.audio", "typescript", reason);
		return false;
	};

	/** Revise a native dispatch that rejected; never leave an unhandled failure. */
	const dispatch = (pending: Promise<unknown>): Promise<boolean> =>
		pending.then(
			() => true,
			(error: unknown) => {
				reportAudioError(error);
				return standDown("native-audio-dispatch-failed");
			},
		);

	switch (intent.type) {
		case "play": {
			pendingPlayStale = false;
			const playIssuedAt = Date.now();
			if (hasDoubleCoveredClips()) {
				console.error(
					"[octavius] native audio: a clip carries both a web source and a native path; standing down the native sink for this gesture to avoid double audio.",
				);
				reviseExecution("timeline.audio", "degraded", "double-covered-clip");
				return Promise.resolve(false);
			}
			return ensureFreshBuffer().then((fresh) => {
				if (!fresh) return standDown("native-buffer-unavailable");
				if (pendingPlayStale) {
					if (isNativeShell()) {
						pvLog("audio play dropped (stale: pause/stop landed during buffer load)");
					}
					reviseExecution("timeline.audio", "degraded", "stale-play-superseded");
					return false;
				}
				if (isNativeShell()) {
					pvLog(`audio play issued ${Date.now() - playIssuedAt}ms after intent (buffer load)`);
				}
				// Use the native session play — no Web Audio graph.
				return dispatch(nativeAudioTransport.sessionPlay());
			});
		}
		case "pause": {
			pendingPlayStale = true;
			if (isNativeShell()) {
				pvLog("audio pause issued (cancels any play waiting on a buffer load)");
			}
			return dispatch(nativeAudioTransport.sessionPause());
		}
		case "seek": {
			return dispatch(nativeAudioTransport.sessionSeek(intent.timeMs));
		}
		case "stop": {
			pendingPlayStale = true;
			return dispatch(
				Promise.all([
					nativeAudioTransport.sessionPause(),
					nativeAudioTransport.sessionSeek(0),
				]),
			);
		}
	}
}

/** Install the native audio driver. No-op outside the shell. Returns a
 * teardown that releases the sink (pause) so disabling the bridge restores
 * the web path exactly.
 */
export function installNativeAudioDriver(): () => void {
	if (installed) return uninstallNativeAudioDriver;
	if (!isNativeShell()) return () => {};
	installed = true;
	return uninstallNativeAudioDriver;
}

/** Release the sink and forget the buffer freshness watermark. */
export function uninstallNativeAudioDriver(): void {
	if (!installed) return;
	installed = false;
	loadedRevision = -1;
	// A play deferred on a buffer load must not survive teardown: the sink it
	// would arm no longer belongs to this lifetime.
	pendingPlayStale = true;
	// Best effort: the session may already be gone.
	void nativeAudioTransport.sessionDispose().catch(() => {
		// Best effort: the webview may already be gone.
	});
}

/** True while native audio intents are routed (shell + installed). */
export function isNativeAudioDriving(): boolean {
	return installed;
}

/** Forget the buffer freshness watermark. Native-authority hydrators
 * (undo/redo/paste/open) call this after applying Rust truth locally: the
 * mixed buffer describes the pre-hydrate project, so the next play must
 * re-render even if no `project-changed` event has landed yet.
 */
export function markNativeAudioStale(): void {
	loadedRevision = -1;
}

/** Mark the native session as current up to the latest revision.
 * Used when continuous parameter updates (volume, effect param, keyframes)
 * were applied live directly to the active session, so `ensureFreshBuffer()`
 * doesn't need to destroy and re-create the session on next play.
 */
export function markNativeAudioSessionCurrent(): void {
	loadedRevision = getLastSeenNativeRevision();
}

/** Read the currently recorded loaded revision (useful for tests and telemetry). */
export function getNativeAudioLoadedRevision(): number {
	return loadedRevision;
}
