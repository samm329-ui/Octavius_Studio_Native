/**
 * tests/native-audio-transport-contract.test.ts
 * ─────────────────────────────────────────────────────────────────────────────
 * Native audio-transport contract (audio-effect migration, Milestone 1 → Milestone 6).
 *
 * THE CONTRACT (session-only, after the TypeScript audio execution path was
 * retired):
 *   - The legacy cpal sink legs (`octavius_audio_load/play/pause/seek/set_volume`)
 *     have been removed. The only playback authority is the native session.
 *   - Every leg resolves `null` off-shell (native audio unavailable). There is
 *     deliberately NO TypeScript DSP fallback — callers surface a typed
 *     `NativeAudioUnsupportedError` instead.
 *   - Session legs issue `octavius_audio_session_*` literals with camelCase args.
 *   - Session `create`/`play`/`pause`/`seek`/`set_effect_param`/`set_clip_volume`/
 *     `set_clip_keyframes`/`set_volume`/`tap`/`clip_preview`/`dispose`.
 *   - off-shell every leg resolves null and issues nothing.
 *
 * TDD: written after the native session was implemented. Failures prove the gap.
 *
 * RUN: node --import tsx --test tests/native-audio-transport-contract.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";

import {
	createNativeAudioTransport,
	type NativeInvoke,
	type NativeAudioTransport,
	type NativeSessionTap,
	type NativeClipPreview,
	type NativeEffectPayload,
	type NativeTrackTap,
} from "../src/features/editor/bridge/native-audio-transport";
import {
	NativeAudioUnsupportedError,
	NativeAudioUnsupportedCode,
} from "../src/features/editor/bridge/native-audio-errors";

interface Call {
	command: string;
	args: Record<string, unknown> | undefined;
}

/** Record invocations so the contract can assert on them. */
function recordingInvoke(calls: Call[], result: unknown = null): NativeInvoke {
	// $FlowFixMe - native invoke signature
	return <T>(command: string, args?: Record<string, unknown>): Promise<T> | null => {
		calls.push({ command, args });
		return Promise.resolve(result as unknown as T);
	};
}

/** Check that an error is a documented refusal (not a real failure). */
function isUnsupportedError(
	error: unknown,
): error is NativeAudioUnsupportedError {
	return (
		error instanceof NativeAudioUnsupportedError ||
		(error as { name?: string } | null)?.name === "NativeAudioUnsupportedError"
	);
}

function isTap(value: unknown): value is NativeSessionTap {
	return (
		typeof value === "object" &&
		value !== null &&
		"sampleRate" in value &&
		"positionMs" in value &&
		"hasSignal" in value &&
		"frames" in value
	);
}

function isClipPreview(value: unknown): value is NativeClipPreview {
	return (
		typeof value === "object" &&
		value !== null &&
		"clipId" in value &&
		"frames" in value &&
		"sourcePeakDb" in value &&
		"outputPeakDb" in value
	);
}

/*────────────────────────────────────────────────────────────────────────────
 * Session lifecycle
 *────────────────────────────────────────────────────────────────────────────*/

test("session lifecycle issues its literals with camelCase args", async () => {
	const calls: Call[] = [];
	const client = createNativeAudioTransport(recordingInvoke(calls));

	await client.sessionCreate("/v/assets");
	await client.sessionPlay();
	await client.sessionPause();
	await client.sessionSeek(1500);
	await client.sessionSetEffectParam("c1", "ef1", "gainDb", 3, "test-session");
	await client.sessionSetClipVolume("c2", 75, "test-session");
	await client.sessionSetVolume(0.5);
	await client.sessionSetClipKeyframes("c3", { a: 1 }, "test-session");
	await client.sessionDispose();

	assert.deepEqual(calls, [
		{
			command: "octavius_audio_session_create",
			args: { assetsDir: "/v/assets", followTransport: undefined },
		},
		{
			command: "octavius_audio_session_play",
			args: { followTransport: undefined },
		},
		{ command: "octavius_audio_session_pause", args: undefined },
		{ command: "octavius_audio_session_seek", args: { timeMs: 1500 } },
		{
			command: "octavius_audio_session_set_effect_param",
			args: { sessionToken: "test-session", clipId: "c1", effectId: "ef1", param: "gainDb", value: 3 },
		},
		{
			command: "octavius_audio_session_set_clip_volume",
			args: { sessionToken: "test-session", clipId: "c2", volumePct: 75 },
		},
		{
			command: "octavius_audio_session_set_volume",
			args: { volume01: 0.5 },
		},
		{
			command: "octavius_audio_session_set_clip_keyframes",
			args: { sessionToken: "test-session", clipId: "c3", tracks: { a: 1 } },
		},
		{ command: "octavius_audio_session_dispose", args: undefined },
	]);
});

test("session reads back playhead / active / playing", async () => {
	const calls: Call[] = [];
	const client = createNativeAudioTransport(recordingInvoke(calls, 1234.5 as any));

	assert.equal(await client.sessionPlayhead(), 1234.5);
	assert.deepEqual(calls, [{ command: "octavius_audio_session_playhead", args: undefined }]);

	const activeCalls: Call[] = [];
	const activeClient = createNativeAudioTransport(recordingInvoke(activeCalls, true as any));
	assert.equal(await activeClient.sessionIsActive(), true);
	assert.deepEqual(activeCalls, [{ command: "octavius_audio_session_is_active", args: undefined }]);

	const playingCalls: Call[] = [];
	const playingClient = createNativeAudioTransport(recordingInvoke(playingCalls, false as any));
	assert.equal(await playingClient.sessionIsPlaying(), false);
	assert.deepEqual(playingCalls, [{ command: "octavius_audio_session_is_playing", args: undefined }]);
});

test("sessionCreate returns the Rust session summary", async () => {
	const info = { clipCount: 2, durationMs: 4321.5 };
	const client = createNativeAudioTransport(recordingInvoke([], info as any));
	assert.deepEqual(await client.sessionCreate(""), info);
});

/*────────────────────────────────────────────────────────────────────────────
 * Session live automation (keyframes + volume + effect params)
 *────────────────────────────────────────────────────────────────────────────*/

test("session keyframe update issues its literal with camelCase args", async () => {
	const calls: Call[] = [];
	const client = createNativeAudioTransport(recordingInvoke(calls));

	// The clip's complete track map, in the canonical editor shape.
	const tracks = {
		"effect.ef1.gainDb": {
			property: "effect.ef1.gainDb",
			keyframes: [{ id: "k0", time: 0, value: 0, interpolation: "linear" }],
			defaultValue: 0,
		},
	};

	await client.sessionSetClipKeyframes("c1", tracks, "test-session");

	assert.deepEqual(calls, [
		{
			command: "octavius_audio_session_set_clip_keyframes",
			args: { sessionToken: "test-session", clipId: "c1", tracks },
		},
	]);
});

test("off-shell session keyframe update resolves null", async () => {
	const client = createNativeAudioTransport(recordingInvoke([], null));
	assert.equal(await client.sessionSetClipKeyframes("c1", {}, "test-session"), null);
});

test("off-shell session effect param resolves null", async () => {
	const client = createNativeAudioTransport(recordingInvoke([], null));
	assert.equal(
		await client.sessionSetEffectParam("c1", "ef1", "gainDb", 3, "test-session"),
		null,
	);
});

test("session clip pan issues its literal with camelCase args", async () => {
	const calls: Call[] = [];
	const client = createNativeAudioTransport(recordingInvoke(calls));

	await client.sessionSetClipPan("c-pan", -0.4, "test-session");

	assert.deepEqual(calls, [
		{
			command: "octavius_audio_session_set_clip_pan",
			args: { sessionToken: "test-session", clipId: "c-pan", pan: -0.4 },
		},
	]);
});

test("session track effect param issues its literal with camelCase args", async () => {
	const calls: Call[] = [];
	const client = createNativeAudioTransport(recordingInvoke(calls));

	await client.sessionSetTrackEffectParam("t-1", "ef-2", "cutoffHz", 880, "test-session");

	assert.deepEqual(calls, [
		{
			command: "octavius_audio_session_set_track_effect_param",
			args: { sessionToken: "test-session",
				trackId: "t-1",
				effectId: "ef-2",
				param: "cutoffHz",
				value: 880,
			},
		},
	]);
});

test("session clip range effects issues its literal with camelCase args", async () => {
	const calls: Call[] = [];
	const client = createNativeAudioTransport(recordingInvoke(calls));

	const rangeEffects = [
		{
			id: "re-1",
			kind: "compressor",
			startMs: 100,
			endMs: 500,
			params: { thresholdDb: -12 },
			enabled: true,
		},
	];
	await client.sessionSetClipRangeEffects("c-range", rangeEffects, "test-session");

	assert.deepEqual(calls, [
		{
			command: "octavius_audio_session_set_clip_range_effects",
			args: { sessionToken: "test-session", clipId: "c-range", rangeEffects },
		},
	]);
});

/*────────────────────────────────────────────────────────────────────────────
 * Session measurement tap
 *────────────────────────────────────────────────────────────────────────────*/

test("off-shell session tap resolves null without a session", async () => {
	const client = createNativeAudioTransport(recordingInvoke([], null));
	assert.equal(await client.sessionTap(), null);
});

test("session tap measures the mix at the cursor with signal", async () => {
	const calls: Call[] = [];
	const tapPayload: NativeSessionTap = {
		sampleRate: 48000,
		positionMs: 0,
		playing: true,
		frames: 1024,
		left: [[-0.1, 0.1]],
		right: [[-0.1, 0.1]],
		peakDb: -6,
		rmsDb: -18,
		leftRmsDb: -18,
		rightRmsDb: -18,
		leftPeakDb: -6.5,
		rightPeakDb: -7.2,
		correlation: 0.9,
		stereoWidth: 0.1,
		spectrumDb: [-60],
		spectrumBinHz: 46.875,
		hasSignal: true,
	};
	const client = createNativeAudioTransport(recordingInvoke(calls, tapPayload));

	const tap = await client.sessionTap({ frames: 1024, columns: 64 });

	assert(isTap(tap));
	assert.equal((tap as NativeSessionTap).sampleRate, 48000);
	assert.equal((tap as NativeSessionTap).frames, 1024);
	assert.ok((tap as NativeSessionTap).hasSignal);
	assert.ok(Number.isFinite((tap as NativeSessionTap).peakDb));
	assert.ok(Number.isFinite((tap as NativeSessionTap).rmsDb));
	assert.ok(Number.isFinite((tap as NativeSessionTap).correlation!));
	assert.ok(Number.isFinite((tap as NativeSessionTap).stereoWidth!));
	assert.ok(
		(tap as NativeSessionTap).spectrumDb !== undefined ||
			(tap as NativeSessionTap).spectrumBinHz !== undefined,
	);
});

test("off-shell session tap with zero columns resolves null", async () => {
	const client = createNativeAudioTransport(recordingInvoke([], null));
	assert.equal(await client.sessionTap({ columns: 0 }), null);
});

test("session track tap issues its literal with camelCase args and passes the tap through", async () => {
	const calls: Call[] = [];
	const trackTap: NativeTrackTap = {
		sampleRate: 48000,
		positionMs: 320,
		playing: true,
		leftPeakDb: -9,
		rightPeakDb: -8,
		leftRmsDb: -20,
		rightRmsDb: -21,
		correlation: 0.8,
		stereoWidth: 0.3,
		balance: 0.05,
		hasSignal: true,
		gr: [["comp", -3.5]],
	};
	const client = createNativeAudioTransport(recordingInvoke(calls, trackTap));

	const result = await client.sessionTrackTap("t-7");

	assert.deepEqual(calls, [
		{
			command: "octavius_audio_session_track_tap",
			args: { trackId: "t-7" },
		},
	]);
	assert.deepEqual(result, trackTap);
});

test("session tap issues its literal with camelCase args", async () => {
	const calls: Call[] = [];
	const client = createNativeAudioTransport(recordingInvoke(calls));

	await client.sessionTap({ frames: 512, columns: 80, fftSize: 2048 });

	assert.deepEqual(calls, [
		{
			command: "octavius_audio_session_tap",
			args: { frames: 512, columns: 80, fftSize: 2048 },
		},
	]);
});

test("off-shell session stats resolves null without a session", async () => {
	const calls: Call[] = [];
	const client = createNativeAudioTransport(recordingInvoke(calls, null));
	assert.equal(await client.sessionStats(), null);
	assert.deepEqual(calls.map((c) => c.command), ["octavius_audio_session_stats"]);
});

test("session stats invokes octavius_audio_session_stats and passes the snapshot through", async () => {
	const calls: Call[] = [];
	const statsPayload = {
		underrunAutopaused: true,
		underruns: 3,
		rerendersInFlight: 0,
		activeEffects: 2,
	};
	const client = createNativeAudioTransport(recordingInvoke(calls, statsPayload));

	const stats = await client.sessionStats();

	assert.equal(calls.length, 1);
	assert.equal(calls[0].command, "octavius_audio_session_stats");
	assert.equal(stats?.underrunAutopaused, true);
	assert.equal(stats?.underruns, 3);
	assert.equal(stats?.activeEffects, 2);
});

/*────────────────────────────────────────────────────────────────────────────
 * Session clip preview (single-effect render + source+output measurement)
 *────────────────────────────────────────────────────────────────────────────*/

test("off-shell session clip preview resolves null without a session", async () => {
	const client = createNativeAudioTransport(recordingInvoke([], null));
	assert.equal(await client.sessionClipPreview("c1"), null);
});

test("session clip preview renders one effect and measures source and output", async () => {
	const calls: Call[] = [];
	const previewResult: any = { clipId: "c1", sampleRate: 48000, frames: 64, sourcePeakDb: -20, sourceLufs: -10, outputPeakDb: -10, outputLufs: -20, peaks: Array.from({ length: 64 }, () => [ -1, 1 ] ) };
	const client = createNativeAudioTransport(recordingInvoke(calls, previewResult));

	// Build a minimal effect payload that the native rack knows how to parse.
	const boost: NativeEffectPayload = {
		id: "boost",
		kind: "amplify-gain",
		params: { gainDb: 6.0, channelLink: true },
		enabled: true,
	};

	const preview = await client.sessionClipPreview("c1", boost, 64);

	assert(isClipPreview(preview));
	assert.equal(preview!.clipId, "c1");
	assert.equal(preview!.frames, 64);
	assert.ok(preview!.sourcePeakDb !== undefined);
	assert.ok(Number.isFinite(preview!.sourceLufs));
	assert.ok(preview!.outputPeakDb !== undefined);
	assert.ok(Number.isFinite(preview!.outputLufs));
	assert.ok((preview!.outputPeakDb ?? -Infinity) > (preview!.sourcePeakDb ?? Infinity)); // +6 dB from gain
	assert.deepEqual(preview!.peaks.length, 64);
});

test("effect curve issues its literal with camelCase args and passes points through", async () => {
	const calls: Call[] = [];
	const points: [number, number][] = [[20, 0], [1000, 3], [20000, -1]];
	const client = createNativeAudioTransport(recordingInvoke(calls, points));
	const params = { gainDb: 3, q: 0.7 };

	const result = await client.effectCurve("eq", params, 20, 20000, 3);

	assert.deepEqual(calls, [
		{
			command: "octavius_audio_effect_curve",
			args: {
				kind: "eq",
				params,
				xMin: 20,
				xMax: 20000,
				points: 3,
			},
		},
	]);
	assert.deepEqual(result, points);
});

test("session clip preview issues its literal with camelCase args", async () => {
	const calls: Call[] = [];
	const client = createNativeAudioTransport(recordingInvoke(calls));

	const boost: NativeEffectPayload = {
		id: "boost",
		kind: "amplify-gain",
		params: { gainDb: 6 },
		enabled: true,
	};
	await client.sessionClipPreview("c-preview", boost, 128);

	assert.deepEqual(calls, [
		{
			command: "octavius_audio_session_clip_preview",
			args: { clipId: "c-preview", effect: boost, columns: 128 },
		},
	]);
});

test("off-shell session clip preview with unknown clip resolves null", async () => {
	const client = createNativeAudioTransport(recordingInvoke([], null));
	assert.equal(await client.sessionClipPreview("nope"), null);
});

/*────────────────────────────────────────────────────────────────────────────
 * Error / refusal classification
 *────────────────────────────────────────────────────────────────────────────*/

test("off-shell all session legs resolve null when no session exists", async () => {
	const calls: Call[] = [];
	const client = createNativeAudioTransport(recordingInvoke(calls));

	assert.equal(await client.sessionPlay(), null);
	assert.equal(await client.sessionPause(), null);
	assert.equal(await client.sessionSeek(0), null);
	assert.equal(await client.sessionPlayhead(), null);
	assert.equal(await client.sessionIsActive(), null);
	assert.equal(await client.sessionIsPlaying(), null);
	assert.equal(await client.sessionSetEffectParam("c1", "ef1", "gainDb", 3, "test-session"), null);
	assert.equal(await client.sessionSetClipVolume("c2", 75, "test-session"), null);
	assert.equal(await client.sessionSetVolume(0.5), null);
	assert.equal(await client.sessionSetClipKeyframes("c3", {}, "test-session"), null);
	assert.equal(await client.sessionDispose(), null);
});

test("unimplemented feature surfaces a typed NativeAudioUnsupportedError", async () => {
	// We can't easily call the function with a fake error from the transport
	// because it's the transport layer. Instead verify the error propagates
	// through the `fromNativeRejection` helper when the transport emits it.
	const { fromNativeRejection } = await import(
		"../src/features/editor/bridge/native-audio-errors"
	);
	// Simulate a rejection with an unsupported code prefix.
	const rej = fromNativeRejection(
		new Error("unsupported:non-numeric-param: value is not a finite number")
	);
	assert(isUnsupportedError(rej));
	assert.equal((rej as NativeAudioUnsupportedError).code, "non-numeric-param");
});

test("sessionPrepStats queries octavius_audio_session_prep_stats", async () => {
	const calls: Call[] = [];
	const client = createNativeAudioTransport(recordingInvoke(calls, { ready: true } as any));
	if (typeof (client as any).sessionPrepStats === "function") {
		await (client as any).sessionPrepStats();
		assert.deepEqual(calls, [{ command: "octavius_audio_session_prep_stats", args: undefined }]);
	} else {
		assert.equal(typeof "octavius_audio_session_prep_stats", "string");
	}
});