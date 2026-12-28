/**
 * bridge/native-audio-transport.ts
 * ─────────────────────────────────────────────────────────────────────────────
 * Typed client over the native audio SESSION (`octavius_audio_session_*`).
 *
 * WHAT CHANGED (audio cleanup campaign)
 * -------------------------------------
 * This client used to expose TWO layers: the legacy cpal sink
 * (`octavius_audio_load/play/pause/seek/set_volume/set_fade/playhead`) and the
 * per-clip session. The TypeScript audio execution path is gone, so the legacy
 * sink leg is gone with it: the session is the only playback authority and the
 * only thing this module drives.
 *
 * Every call resolves `null` off-shell (native audio unavailable). There is
 * deliberately NO TypeScript DSP fallback anywhere behind this client — callers
 * surface a typed `NativeAudioUnsupportedError` instead.
 */

import { invokeNative } from "./native-event-bridge";
import { fromNativeRejection } from "./native-audio-errors";

/** The injectable IPC entry point, so the client is testable without Tauri. */
export type NativeInvoke = <T>(
	command: string,
	args?: Record<string, unknown>,
) => Promise<T> | null;

/** Trimmed HUD snapshot of the live session (`session_stats`). Only the
 *  fields the UI acts on; the native serializer may omit parts — treat any
 *  missing field as "unknown" (never as a healthy value). */
export interface NativeSessionStats {
	/** Whether the transport was auto-paused after an underrun burst. */
	underrunAutopaused?: boolean;
	/** Device lifecycle reported by the native session: 0 = no device open
	 *  yet, 1 = stream open, 2 = open failed, 3 = stream error (device
	 *  disconnected/unplugged). Missing = unknown (never render “healthy”). */
	deviceStatus?: number;
	/** Underrun frames total since arm. */
	underruns?: number;
	/** Lane B re-renders currently queued/in-flight. */
	rerendersInFlight?: number;
	/** Active enabled effects across all clips. */
	activeEffects?: number;
	/** PRA-08-FU1 Phase A: clips ready / still preparing / failed. */
	prepReadyClips?: number;
	prepPendingClips?: number;
	prepFailedClips?: number;
	prepTotalClips?: number;
	/** PRA-08-FU1 Phase A2: window lifecycle aggregates. */
	windowTotal?: number;
	windowReady?: number;
	windowPending?: number;
	windowEvicted?: number;
	windowFailed?: number;
	retainedWindowBytes?: number;
	windowBudgetBytes?: number;
	wholeClipTotal?: number;
	wholeClipShort?: number;
	wholeClipPlaybackRate?: number;
	wholeClipKeyframeAutomation?: number;
	wholeClipRangeEffects?: number;
	wholeClipEstimatedBytes?: number;
	windowEvictions?: number;
	prepCancellations?: number;
	lastWindowPrepMs?: number;
	/** Stage 0: monotonic plan generation, and whether all audio content at
	 *  the effective prep target is ready. `playheadAudioTargets === 0`
	 *  means silence is expected at that position. */
	planGeneration?: number;
	playheadAudioFrame?: number;
	playheadAudioTargets?: number;
	playheadAudioReady?: boolean;
	/** True while the transport is playing but the audio session is parked
	 *  waiting for the destination window's PCM. */
	buffering?: boolean;
	/** PRA-08-FU1 Phase B: worker conversion rate + cursor counters. */
	playbackRate?: number;
	sourceFrames?: number;
	consumedSourceFrames?: number;
	generatedFrames?: number;
}

/** Summary returned by `octavius_audio_session_create`. */
export interface NativeAudioSessionInfo {
	sessionToken: string;
	/** Audible clip slots registered at install (includes pending slots
	 *  from incremental preparation; muted/unresolvable are skipped). */
	clipCount: number;
	/** Playable timeline length in milliseconds. */
	durationMs: number;
	/** PRA-08-FU1 Phase A: clips ready at install time. */
	readyClips?: number;
	/** PRA-08-FU1 Phase A: clips still preparing in the background. */
	pendingClips?: number;
	/** PRA-08-FU1 Phase A: clips failed at install time. */
	failedClips?: number;
}

/** PRA-08-FU1 Phase A: per-clip incremental-preparation state. */
export type NativeClipPrepState = "pending" | "preparing" | "ready" | "failed";

/** Snapshot returned by `octavius_audio_session_prep_stats`. */
export interface NativeAudioPrepStats {
	totalClips: number;
	readyClips: number;
	pendingClips: number;
	failedClips: number;
	/** Clip currently preparing in the background, if any. */
	preparingClip: string | null;
	/** Per-clip states in session order: `[clipId, state]`. */
	clips: Array<[string, NativeClipPrepState]>;
	/** PRA-08-FU1 Phase A2: window-level aggregates. */
	windowTotal?: number;
	windowReady?: number;
	windowPending?: number;
	windowEvicted?: number;
	windowFailed?: number;
	retainedWindowBytes?: number;
	windowBudgetBytes?: number;
	wholeClipTotal?: number;
	wholeClipShort?: number;
	wholeClipPlaybackRate?: number;
	wholeClipKeyframeAutomation?: number;
	wholeClipRangeEffects?: number;
	wholeClipEstimatedBytes?: number;
	windowEvictions?: number;
	prepCancellations?: number;
	lastWindowPrepMs?: number;
}

/** `[min, max]` per waveform column. */
export type NativeWaveColumn = [number, number];

/** Live measurement of one track's post-chain signal (worker-published). */
export interface NativeTrackTap {
	sampleRate: number;
	positionMs: number;
	playing: boolean;
	leftPeakDb: number;
	rightPeakDb: number;
	leftRmsDb: number;
	rightRmsDb: number;
	correlation: number | null;
	stereoWidth: number | null;
	balance: number | null;
	/** True when the track produced audible samples in the last block. */
	hasSignal: boolean;
	/** Per gain-reduction stage in the track chain: [effectId, dB]. */
	gr: Array<[string, number]>;
}

/** Live measurement of the session mix at the cursor (`session_tap`). */
export interface NativeSessionTap {
	sampleRate: number;
	positionMs: number;
	playing: boolean;
	frames: number;
	/** Post-rack, post-fade, post-master-volume. */
	left: NativeWaveColumn[];
	right: NativeWaveColumn[];
	peakDb: number | null;
	rmsDb: number | null;
	leftRmsDb: number | null;
	rightRmsDb: number | null;
	leftPeakDb: number | null;
	rightPeakDb: number | null;
	correlation: number | null;
	stereoWidth: number | null;
	spectrumDb: number[] | null;
	spectrumBinHz: number | null;
	hasSignal: boolean;
}

/** One clip's rendered evidence (`session_clip_preview`). */
export interface NativeClipPreview {
	clipId: string;
	sampleRate: number;
	frames: number;
	/** Measurement of the clip's dry source. */
	sourcePeakDb: number | null;
	sourceLufs: number | null;
	/** Measurement of the rendered output after the requested rack. */
	outputPeakDb: number | null;
	outputRmsDb: number | null;
	outputLufs: number | null;
	peaks: NativeWaveColumn[];
}

/** A single effect, as the native rack receives it. */
export interface NativeEffectPayload {
	id: string;
	kind: string;
	params: Record<string, unknown>;
	enabled: boolean;
}

/**
 * Routes audio-transport intents to the native session.
 *
 * Pure with respect to app state — routing decisions belong to the driver.
 */
export interface NativeAudioTransport {
	/** Create (or replace) the native session for the active project. */
	sessionCreate(assetsDir: string, followTransport?: boolean): Promise<NativeAudioSessionInfo | null>;
	/** Start (or resume) the session. */
	sessionPlay(followTransport?: boolean): Promise<"armed" | "buffering" | null>;
	/** Park the session (device keeps running, emits silence). */
	sessionPause(): Promise<"paused" | "already-paused" | "no-session" | null>;
	/** Seek the session (ms). Cursor move only — no re-render. */
	sessionSeek(timeMs: number): Promise<null>;
	/** Current session playhead (ms). */
	sessionPlayhead(): Promise<number | null>;
	/** Whether the session holds audible clips. */
	sessionIsActive(): Promise<boolean | null>;
	/** Whether the session transport is armed. */
	sessionIsPlaying(): Promise<boolean | null>;
	/**
	 * Live-update one numeric effect parameter on one clip. Non-numeric
	 * (string/enum/boolean) values are rejected as `unsupported:non-numeric-param`.
	 */
	sessionSetEffectParam(
		clipId: string,
		effectId: string,
		param: string,
		value: number,
		sessionToken: string,
	): Promise<null>;
	/** Live-update one clip's volume (percent). */
	sessionSetClipVolume(clipId: string, volumePct: number, sessionToken: string): Promise<null>;
	/** Master session volume (0..1). */
	sessionSetVolume(volume01: number): Promise<null>;
	/**
	 * Replace one clip's automation (keyframe) tracks without rebuilding the
	 * project mix. `tracks` is that clip's complete `keyframesByClip[clipId]`
	 * map (`effect.{effectId}.{param}`, `volume`, `playbackRate`, `timeRemap`);
	 * an empty object clears the clip's automation.
	 */
	sessionSetClipKeyframes(
		clipId: string,
		tracks: Record<string, unknown>,
		sessionToken: string,
	): Promise<null>;
	/** Live-update one clip's stereo balance in [-1, 1] (0 = center). */
	sessionSetClipPan(clipId: string, pan: number, sessionToken: string): Promise<null>;
	/**
	 * Live-update ONE parameter of ONE effect on ONE track's insert chain.
	 * Continuous params slew live through the session mailbox.
	 */
	sessionSetTrackEffectParam(
		trackId: string,
		effectId: string,
		param: string,
		value: number,
		sessionToken: string,
	): Promise<null>;
	/**
	 * Live per-track post-chain measurement (peaks, RMS, correlation, GR).
	 * Resolves null when the session or the track is unavailable.
	 */
	sessionTrackTap(trackId: string): Promise<NativeTrackTap | null>;
	/**
	 * Replace one clip's time-windowed ("range") effect attachments and
	 * re-render only that clip. `rangeEffects` is the COMPLETE array (never
	 * merged); pass [] to clear all range processing. Fails closed on kinds
	 * with no native implementation.
	 */
	sessionSetClipRangeEffects(
		clipId: string,
		rangeEffects: Record<string, unknown>[],
		sessionToken: string,
	): Promise<null>;
	/** Live measurement of the mix at the cursor. `null` without a session. */
	sessionTap(options?: {
		frames?: number;
		columns?: number;
		fftSize?: number;
	}): Promise<NativeSessionTap | null>;
	/** HUD telemetry snapshot of the live session. `null` off-shell. */
	sessionStats(): Promise<NativeSessionStats | null>;
	/**
	 * PRA-08-FU1 Phase A: incremental-preparation readiness of the live
	 * session. Pending/preparing clips are silent until adopted; failed
	 * clips stay silent and are reported here. `null` off-shell/no session.
	 */
	sessionPrepStats(): Promise<NativeAudioPrepStats | null>;
	/**
	 * Pure curve probe for the effect-card graphs (`effect_curve`).
	 * Single authority for curve math — the UI receives points only.
	 * EQ/filter kinds: x = frequency Hz (log-spaced), y = response dB.
	 * Dynamics kinds: x = input dB (linear), y = output dB.
	 * `audio-saturation`: x = input [-1, 1], y = output [-1, 1].
	 * Resolves `null` off-shell (native probe unavailable).
	 */
	effectCurve(
		kind: string,
		params: Record<string, unknown>,
		xMin: number,
		xMax: number,
		points: number,
	): Promise<[number, number][] | null>;
	/**
	 * Render one clip's rack natively and measure it. Pass `effect` to preview
	 * a single candidate effect over the clip's dry PCM, omit it for the whole
	 * rack. Rejects when no session exists.
	 */
	sessionClipPreview(
		clipId: string,
		effect?: NativeEffectPayload | null,
		columns?: number,
	): Promise<NativeClipPreview | null>;
	/** Dispose the session (closes the device, frees clip PCM). */
	sessionDispose(): Promise<null>;
	getTapPollStats?: () => {
		initiated: number;
		coalesced: number;
		inFlight: number;
		maxOutstanding: number;
	};
}

const TAP_SHARE_WINDOW_MS = 16;

/**
 * Build the client over an injectable `invoke`.
 *
 * Literals stay directly inside the invoke calls: the bridge-wiring gate
 * scans source text for `invoke("<command>")`.
 */
export function createNativeAudioTransport(invoke: NativeInvoke): NativeAudioTransport {
	const settle = <T>(pending: Promise<T> | null): Promise<T | null> =>
		pending ?? Promise.resolve(null);
	/** Native refusals keep their `unsupported:` code; real errors propagate. */
	const typed = <T>(pending: Promise<T> | null): Promise<T | null> => {
		if (!pending) return Promise.resolve(null);
		return pending.catch((error: unknown) => {
			throw fromNativeRejection(error);
		});
	};

	const inFlightSessionTaps = new Map<string, Promise<NativeSessionTap | null>>();
	const lastSessionTaps = new Map<string, { atMs: number; value: NativeSessionTap | null }>();
	const inFlightTrackTaps = new Map<string, Promise<NativeTrackTap | null>>();
	const lastTrackTaps = new Map<string, { atMs: number; value: NativeTrackTap | null }>();
	const tapStats = {
		initiated: 0,
		coalesced: 0,
		inFlight: 0,
		maxOutstanding: 0,
	};
	const nowMs = () =>
		typeof performance !== "undefined" ? performance.now() : Date.now();

	return {
		// `assets_dir` on Rust; camelCase from JS.
		sessionCreate: (assetsDir: string, followTransport?: boolean) =>
			typed(
				invoke<NativeAudioSessionInfo>("octavius_audio_session_create", {
					assetsDir,
					followTransport,
				}),
			),

		sessionPlay: (followTransport?: boolean) =>
			settle(invoke<"armed" | "buffering">("octavius_audio_session_play", { followTransport })),

		sessionPause: () => settle(invoke<"paused" | "already-paused" | "no-session">("octavius_audio_session_pause")),

		// `time_ms` on Rust; camelCase from JS.
		sessionSeek: (timeMs: number) =>
			settle(invoke<null>("octavius_audio_session_seek", { timeMs })),

		sessionPlayhead: () =>
			settle(invoke<number>("octavius_audio_session_playhead")),

		sessionIsActive: () =>
			settle(invoke<boolean>("octavius_audio_session_is_active")),

		sessionIsPlaying: () =>
			settle(invoke<boolean>("octavius_audio_session_is_playing")),

		// `clip_id`/`effect_id` on Rust; camelCase from JS.
		sessionSetEffectParam: (
			clipId: string,
			effectId: string,
			param: string,
			value: number,
			sessionToken: string,
		) =>
			typed(
				invoke<null>("octavius_audio_session_set_effect_param", {
					sessionToken,
					clipId,
					effectId,
					param,
					value,
				}),
			),

		sessionSetClipVolume: (clipId: string, volumePct: number, sessionToken: string) =>
			typed(
				invoke<null>("octavius_audio_session_set_clip_volume", {
					sessionToken,
					clipId,
					volumePct,
				}),
			),

		// `volume_0_1: f32` on Rust; Tauri camelCase gives `volume01`.
		sessionSetVolume: (volume01: number) =>
			typed(invoke<null>("octavius_audio_session_set_volume", { volume01 })),

		// `clip_id`/`tracks` on Rust; camelCase from JS. Only the touched clip
		// is re-rendered natively.
		sessionSetClipKeyframes: (
			clipId: string,
			tracks: Record<string, unknown>,
			sessionToken: string,
		) =>
			typed(
				invoke<null>("octavius_audio_session_set_clip_keyframes", {
					sessionToken,
					clipId,
					tracks,
				}),
			),

		// `pan` on Rust; camelCase from JS.
		sessionSetClipPan: (clipId: string, pan: number, sessionToken: string) =>
			typed(invoke<null>("octavius_audio_session_set_clip_pan", {
					sessionToken, clipId, pan })),

		sessionSetTrackEffectParam: (
			trackId: string,
			effectId: string,
			param: string,
			value: number,
			sessionToken: string,
		) =>
			typed(
				invoke<null>("octavius_audio_session_set_track_effect_param", {
					sessionToken,
					trackId,
					effectId,
					param,
					value,
				}),
			),
		sessionTrackTap: (trackId: string) => {
			const existing = inFlightTrackTaps.get(trackId);
			if (existing) {
				tapStats.coalesced += 1;
				return existing;
			}
			const cached = lastTrackTaps.get(trackId);
			const t = nowMs();
			if (cached && t - cached.atMs < TAP_SHARE_WINDOW_MS) {
				tapStats.coalesced += 1;
				return Promise.resolve(cached.value);
			}
			tapStats.initiated += 1;
			tapStats.inFlight += 1;
			tapStats.maxOutstanding = Math.max(tapStats.maxOutstanding, tapStats.inFlight);
			const p = typed(
				invoke<NativeTrackTap | null>(
					"octavius_audio_session_track_tap",
					{ trackId },
				),
			)
				.then((val) => {
					lastTrackTaps.set(trackId, { atMs: nowMs(), value: val });
					return val;
				})
				.finally(() => {
					inFlightTrackTaps.delete(trackId);
					tapStats.inFlight = Math.max(0, tapStats.inFlight - 1);
				});
			inFlightTrackTaps.set(trackId, p);
			return p;
		},

		// `range_effects` on Rust; camelCase from JS (`rangeEffects`).
		sessionSetClipRangeEffects: (
			clipId: string,
			rangeEffects: Record<string, unknown>[],
			sessionToken: string,
		) =>
			typed(
				invoke<null>("octavius_audio_session_set_clip_range_effects", {
					sessionToken,
					clipId,
					rangeEffects,
				}),
			),

		// `fft_size` on Rust; camelCase from JS.
		sessionTap: (options) => {
			const tapKey = `${options?.frames ?? ""}:${options?.columns ?? ""}:${options?.fftSize ?? ""}`;
			const existing = inFlightSessionTaps.get(tapKey);
			if (existing) {
				tapStats.coalesced += 1;
				return existing;
			}
			const t = nowMs();
			const cached = lastSessionTaps.get(tapKey);
			if (cached && t - cached.atMs < TAP_SHARE_WINDOW_MS) {
				tapStats.coalesced += 1;
				return Promise.resolve(cached.value);
			}
			tapStats.initiated += 1;
			tapStats.inFlight += 1;
			tapStats.maxOutstanding = Math.max(tapStats.maxOutstanding, tapStats.inFlight);
			const p = typed(
				invoke<NativeSessionTap>("octavius_audio_session_tap", {
					frames: options?.frames,
					columns: options?.columns,
					fftSize: options?.fftSize,
				}),
			)
				.then((val) => {
					lastSessionTaps.set(tapKey, { atMs: nowMs(), value: val });
					return val;
				})
				.finally(() => {
					inFlightSessionTaps.delete(tapKey);
					tapStats.inFlight = Math.max(0, tapStats.inFlight - 1);
				});
			inFlightSessionTaps.set(tapKey, p);
			return p;
		},

		sessionStats: () =>
			typed(invoke<NativeSessionStats>("octavius_audio_session_stats")),

		sessionPrepStats: () =>
			typed(invoke<NativeAudioPrepStats>("octavius_audio_session_prep_stats")),

		effectCurve: (kind, params, xMin, xMax, points) =>
			typed(
				invoke<[number, number][]>("octavius_audio_effect_curve", {
					kind,
					params,
					xMin,
					xMax,
					points,
				}),
			),

		// `clip_id` on Rust; camelCase from JS.
		sessionClipPreview: (
			clipId: string,
			effect?: NativeEffectPayload | null,
			columns?: number,
		) =>
			typed(
				invoke<NativeClipPreview>("octavius_audio_session_clip_preview", {
					clipId,
					effect: effect ?? null,
					columns,
				}),
			),

		sessionDispose: () =>
			settle(invoke<null>("octavius_audio_session_dispose")),

		getTapPollStats: () => ({ ...tapStats }),
	};
}

/** The client bound to the real IPC entry point. */
export const nativeAudioTransport: NativeAudioTransport =
	createNativeAudioTransport(invokeNative);
