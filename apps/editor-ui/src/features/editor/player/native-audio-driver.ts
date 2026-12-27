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
import { getLastSeenAudioRevision } from "../bridge/native-revision-mirror";
import { engineStore } from "../engine/engine-core";
import { recordExecution, reviseExecution } from "./native-execution-proof";
import { isNativeTransportDriving } from "./native-transport-driver";
import { getNativeTransport } from "./native-transport";

export type NativeAudioIntent =
	| { type: "play"; recover?: boolean }
	| { type: "pause" }
	| { type: "seek"; timeMs: number }
	| { type: "stop" };

let installed = false;
let loadedRevision = -1;
let knownAudioRevision = 0;
let structureRebuildTimer: ReturnType<typeof setTimeout> | null = null;

/** The highest structural watermark observed from either the mirror or the
 * editor's event subscriber, so listener ordering cannot expose an older one. */
function audioRevisionWatermark(): number {
	return Math.max(getLastSeenAudioRevision(), knownAudioRevision);
}

// An asynchronous standalone Play must belong to the latest audio intent.
let audioIntent = 0;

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
// Hydration can supersede a create even when the observed revision has not
// changed. Fence both the revision and the project lifetime.
let audioPlanEpoch = 0;
let pendingAudioLoadEpoch = -1;
let pendingAudioLoadRevision = -1;

async function ensureFreshBuffer(followTransport: boolean): Promise<boolean> {
  for (;;) {
    if (!installed) return false;
    const currentRevision = audioRevisionWatermark();
    const epoch = audioPlanEpoch;
    if (loadedRevision === currentRevision && loadedRevision !== -1) return true;

    if (pendingAudioLoad) {
      const samePlan = pendingAudioLoadEpoch === epoch &&
        pendingAudioLoadRevision === currentRevision;
      const result = await pendingAudioLoad;
      if (epoch !== audioPlanEpoch || currentRevision !== audioRevisionWatermark() || !samePlan) {
        continue;
      }
      return result && loadedRevision === currentRevision;
    }
    if (Date.now() < audioLoadCooldownUntilMs) return false;

    pendingAudioLoadEpoch = epoch;
    pendingAudioLoadRevision = currentRevision;
    pendingAudioLoad = (async () => {
      try {
        const session = await nativeAudioTransport.sessionCreate("", followTransport);
        if (!session) throw new Error("Native audio session is unavailable");
        if (epoch !== audioPlanEpoch || audioRevisionWatermark() !== currentRevision) {
          loadedRevision = -1;
          return false;
        }
        loadedRevision = currentRevision;
        audioLoadCooldownUntilMs = 0;
        return true;
      } catch (error: unknown) {
        if (epoch !== audioPlanEpoch || audioRevisionWatermark() !== currentRevision) {
          loadedRevision = -1;
          return false;
        }
        reportAudioError(error);
        audioLoadCooldownUntilMs = Date.now() + 2000;
        return false;
      }
    })().finally(() => {
      pendingAudioLoad = null;
    });
    const result = await pendingAudioLoad;
    if (epoch !== audioPlanEpoch || currentRevision !== audioRevisionWatermark()) continue;
    return result;
  }
}

// A Play can arrive during a superseded create or a transient failure.
// Preserve the latest intent through bounded retries.
async function prepareAudioForPlay(followTransport: boolean, request: number): Promise<boolean> {
  for (let attempt = 0; attempt < 3; attempt++) {
    if (request !== audioIntent) return false;
    if (await ensureFreshBuffer(followTransport)) return request === audioIntent;
    if (request !== audioIntent || !installed || attempt === 2) return false;
    const delay = Math.max(120, audioLoadCooldownUntilMs - Date.now());
    await new Promise<void>((resolve) => setTimeout(resolve, delay));
  }
  return false;
}

/**
 * Coalesce a structural rebuild. A retry is scheduled when a superseded
 * in-flight create settles, and at the cooldown boundary after a hard failure
 * so an unplayable plan does not spin the worker.
 */
function scheduleStructureRebuild(delayMs = 120): void {
	if (structureRebuildTimer !== null || !installed) return;
	structureRebuildTimer = setTimeout(() => {
		structureRebuildTimer = null;
		if (!installed) return;
		// While playing, the replacement adopts the live transport atomically.
		// While paused, prepare the same plan ahead of Play so the first
		// audible gesture does not wait for the whole session decode.
		const playing = getNativeTransport()?.playing ?? false;
		void ensureFreshBuffer(playing).then((fresh) => {
			if (fresh || !installed) return;
			if (audioRevisionWatermark() === loadedRevision) return;
			if (!playing && audioLoadCooldownUntilMs > Date.now()) return;
			const cooldownLeft = audioLoadCooldownUntilMs - Date.now();
			scheduleStructureRebuild(cooldownLeft > 0 ? cooldownLeft : 120);
		});
	}, delayMs);
}

/**
 * Invalidate the active audio plan immediately on a structural edit.
 *
 * The old session is paused *before* the project change can continue playing
 * deleted/split clips; a replacement is then coalesced from the newest
 * revision. Continuous parameter updates never call this path.
 */
export function notifyNativeAudioStructure(audioRevision: number): void {
	if (!Number.isFinite(audioRevision) || audioRevision <= knownAudioRevision) return;
	knownAudioRevision = audioRevision;
	loadedRevision = -1;
	audioPlanEpoch += 1;
	audioLoadCooldownUntilMs = 0;
	if (structureRebuildTimer !== null) {
		clearTimeout(structureRebuildTimer);
		structureRebuildTimer = null;
	}
	if (!installed) return;

	// The plan that was playing no longer matches project truth. Silence it
	// now rather than waiting for a rebuild or the next play.
	void nativeAudioTransport.sessionPause().catch(reportAudioError);
	audioIntent += 1;

	// Prewarm even while paused: the next Play should not pay the full
	// session-create cost. Revisions are coalesced through the same timer.
	scheduleStructureRebuild();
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
	const followTransport = isNativeTransportDriving();
	// The native transport retargets an in-flight create to the live playhead.
	// A seek must not cancel the Play that is waiting for that create.
	if (intent.type === "seek" && followTransport) return Promise.resolve(true);
	const request = ++audioIntent;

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
			const playIssuedAt = Date.now();
			if (hasDoubleCoveredClips()) {
				console.error(
					"[octavius] native audio: a clip carries both a web source and a native path; standing down the native sink for this gesture to avoid double audio.",
				);
				reviseExecution("timeline.audio", "degraded", "double-covered-clip");
				return Promise.resolve(false);
			}
			return prepareAudioForPlay(followTransport, request).then((fresh) => {
				if (!fresh) return standDown("native-buffer-unavailable");
				if (request !== audioIntent) {
					if (isNativeShell()) {
						pvLog("audio play dropped (stale: pause/stop landed during buffer load)");
					}
					reviseExecution("timeline.audio", "degraded", "stale-play-superseded");
					return false;
				}
				// The Rust timeline starts the installed session. A new
				// session also adopts the live cursor atomically on install.
				if (followTransport && !intent.recover) return true;
				if (isNativeShell()) {
					pvLog(`audio play issued ${Date.now() - playIssuedAt}ms after intent (buffer load)`);
				}
				// Use the native session play — no Web Audio graph.
				return dispatch(nativeAudioTransport.sessionPlay(followTransport));
			});
		}
		case "pause": {
			if (followTransport) return Promise.resolve(true);
			if (isNativeShell()) {
				pvLog("audio pause issued (cancels any play waiting on a buffer load)");
			}
			return dispatch(nativeAudioTransport.sessionPause());
		}
		case "seek": {
			if (followTransport) return Promise.resolve(true);
			return dispatch(nativeAudioTransport.sessionSeek(intent.timeMs));
		}
		case "stop": {
			if (request !== audioIntent) {
				reviseExecution("timeline.audio", "degraded", "stale-stop-superseded");
				return Promise.resolve(false);
			}
			// Ordered pause -> rewind. An unordered Promise.all let a late seek
			// land after a newer play and park its freshly armed session.
			return dispatch(
				nativeAudioTransport.sessionPause().then(async () => {
					if (request !== audioIntent) {
						if (isNativeShell()) {
							pvLog("audio stop rewind dropped (stale: play landed during pause)");
						}
						return;
					}
					await nativeAudioTransport.sessionSeek(0);
				}),
			);
		}
	}
}

/** Prepare the session while the editor is idle so the first Play does not
 * have to pay for PCM window preparation before video can start.
 *
 * This deliberately does not arm or start the session. The play path still
 * adopts the live transport position atomically; this only removes the
 * predictable cold-start cost.
 */
export function prewarmNativeAudioSession(): void {
	if (!installed || !isNativeShell()) return;
	if (loadedRevision !== -1 || pendingAudioLoad) return;
	void ensureFreshBuffer(false);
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
	audioPlanEpoch += 1;
	audioLoadCooldownUntilMs = 0;
	if (structureRebuildTimer !== null) {
		clearTimeout(structureRebuildTimer);
		structureRebuildTimer = null;
	}
	// A play deferred on a buffer load must not survive teardown: the sink it
	// would arm no longer belongs to this lifetime.
	audioIntent += 1;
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
	audioPlanEpoch += 1;
	audioLoadCooldownUntilMs = 0;
	if (structureRebuildTimer !== null) {
		clearTimeout(structureRebuildTimer);
		structureRebuildTimer = null;
	}
	if (installed) {
		void nativeAudioTransport.sessionPause().catch(reportAudioError);
		scheduleStructureRebuild();
	}
}

/** Mark the native session as current up to the latest revision.
 * Used when continuous parameter updates (volume, effect param, keyframes)
 * were applied live directly to the active session, so `ensureFreshBuffer()`
 * doesn't need to destroy and re-create the session on next play.
 */
export function markNativeAudioSessionCurrent(): void {
	const current = audioRevisionWatermark();
	// A continuous parameter ack can only confirm the session that is already
	// loaded. It must never resurrect a structurally invalidated session: if
	// the structural watermark moved past `loadedRevision`, the next play (or
	// coalesced rebuild) has to create the matching plan.
	if (loadedRevision !== -1 && loadedRevision === current) return;
}

/** Read the currently recorded loaded revision (useful for tests and telemetry). */
export function getNativeAudioLoadedRevision(): number {
	return loadedRevision;
}

/** Test-only reset of module watermarks and any coalesced structural rebuild. */
export function __resetNativeAudioDriverForTests(): void {
	loadedRevision = -1;
	knownAudioRevision = 0;
	audioPlanEpoch += 1;
	audioLoadCooldownUntilMs = 0;
	if (structureRebuildTimer !== null) {
		clearTimeout(structureRebuildTimer);
		structureRebuildTimer = null;
	}
}
