/**
 * tests/native-audio-lab-contract.test.ts
 *
 * Native Audio Lab contract (`octavius_audio_lab_process` /
 * `octavius_audio_lab_apply`).
 *
 * THE CONTRACT:
 *   - the legs issue their literals with camelCase args (`nativePath`,
 *     optional `inMs`/`outMs`/`displayName`, `fxState` — the Tauri v2
 *     camelCasing of the Rust `fx_state` parameter; `state` is the
 *     standalone server's HTTP payload key and must NOT be sent here);
 *   - omitted range/name keys are NOT sent (the shell then uses the whole
 *     file / stem-derived name) rather than nulls;
 *   - off-shell the legs resolve null and issue nothing;
 *   - the process report shape is the one the panel reads: peaks, spectrogram,
 *     spectrum, clicks and nullable dB fields (JSON `-inf` arrives as null).
 *
 * RUN: node --import tsx --test tests/native-audio-lab-contract.test.ts
 */

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import {
	type AudioLabProcessReport,
	type NativeInvoke,
	createNativeAudioLabClient,
} from "../src/features/editor/bridge/native-audio-lab-client";

interface Call {
	command: string;
	args: Record<string, unknown> | undefined;
}

function recordingInvoke(calls: Call[], result: unknown = null): NativeInvoke {
	return <T>(command: string, args?: Record<string, unknown>) => {
		calls.push({ command, args });
		return Promise.resolve(result as unknown as T);
	};
}

const REPORT: AudioLabProcessReport = {
	ok: true,
	audioPath: "/p/assets/audio-lab-cache/lab-1.wav",
	audition: "cleaned",
	lufsBefore: -26.4,
	lufsAfter: -14.0,
	peakDbAfter: -1.2,
	truePeakDbAfter: -1.1,
	truePeakDbExported: -1.1,
	durationSec: 3,
	sampleRate: 48000,
	channels: 1,
	peaks: [[0, 0.5, 0.1]],
	origPeaks: [[0, 0.6, 0.2]],
	residualPeaks: null,
	spectrogram: { cols: 240, rows: 96, data: [] },
	spectrum: [0],
	clicks: [1.37],
	clicksRemoved: 1,
	manualFilledRegions: 0,
	nrProfileSource: "auto",
	nrProfileDurationSec: 0,
	nrReductionDb: null,
	speechLeakageDb: null,
	nrProfileSpectrumDb: [],
	nrMode: "wiener",
};

test("process issues its literal with camelCase args and omits absent range keys", async () => {
	const calls: Call[] = [];
	const client = createNativeAudioLabClient(recordingInvoke(calls, REPORT));

	const report = await client.process({
		nativePath: "/p/assets/take.wav",
		state: { nrOn: true },
	});
	assert.equal(calls.length, 1);
	assert.equal(calls[0].command, "octavius_audio_lab_process");
	assert.deepEqual(calls[0].args, {
		nativePath: "/p/assets/take.wav",
		fxState: { nrOn: true },
	});
	assert.equal(report?.audioPath, "/p/assets/audio-lab-cache/lab-1.wav");
	assert.equal(report?.lufsAfter, -14.0);
});

test("process sends inMs/outMs when the clip is trimmed", async () => {
	const calls: Call[] = [];
	const client = createNativeAudioLabClient(recordingInvoke(calls, REPORT));
	await client.process({
		nativePath: "/p/assets/take.wav",
		inMs: 1200,
		outMs: 4200,
		state: {},
	});
	assert.deepEqual(calls[0].args, {
		nativePath: "/p/assets/take.wav",
		inMs: 1200,
		outMs: 4200,
		fxState: {},
	});
});

test("apply issues its literal and returns the registered asset identity", async () => {
	const calls: Call[] = [];
	const asset = {
		id: "asset-9",
		name: "take (Cleaned).wav",
		source_name: "take (Cleaned).wav",
		kind: "audio",
		duration_ms: 3000,
		width: null,
		height: null,
		path: "/p/assets/ab12cd34.wav",
		size_bytes: 12345,
		mime: "audio/wav",
		storage_mode: "managed",
		content_hash: "ab12",
	};
	const client = createNativeAudioLabClient(recordingInvoke(calls, asset));

	const result = await client.apply({
		nativePath: "/p/assets/take.wav",
		inMs: 1200,
		outMs: 4200,
		state: { nrOn: true },
		displayName: "take (Cleaned).wav",
	});
	assert.equal(calls[0].command, "octavius_audio_lab_apply");
	assert.deepEqual(calls[0].args, {
		nativePath: "/p/assets/take.wav",
		inMs: 1200,
		outMs: 4200,
		fxState: { nrOn: true },
		displayName: "take (Cleaned).wav",
	});
	assert.equal(result?.id, "asset-9");
	assert.equal(result?.path, "/p/assets/ab12cd34.wav");
});

test("wire keys match the Rust command signatures (fx_state -> fxState)", async () => {
	// Cross-language guard: Tauri v2 camelCases snake_case Rust params, so
	// the client must send exactly the derived keys. The previous `state`
	// key (copied from the standalone server's HTTP payload) matched no
	// Rust parameter and every call rejected before running.
	const rust = readFileSync(
		"../desktop/src-tauri/src/commands/audio_lab.rs",
		"utf8",
	);
	const derivedKeys = (fnName: string): string[] => {
		const m = rust.match(
			new RegExp(
				`pub\\(crate\\) async fn ${fnName}\\(([\\s\\S]*?)\\)\\s*->`,
			),
		);
		assert.ok(m, `signature not found for ${fnName}`);
		return m[1]
			.split(",")
			.map((seg) => seg.split(":")[0].trim())
			.filter((name) => name && name !== "app")
			.map((name) => name.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase()))
			.sort();
	};

	const calls: Call[] = [];
	const client = createNativeAudioLabClient(recordingInvoke(calls, REPORT));
	await client.process({
		nativePath: "/p/assets/take.wav",
		inMs: 1200,
		outMs: 4200,
		state: {},
	});
	await client.apply({
		nativePath: "/p/assets/take.wav",
		inMs: 1200,
		outMs: 4200,
		state: {},
		displayName: "take (Cleaned).wav",
	});
	assert.deepEqual(
		Object.keys(calls[0].args ?? {}).sort(),
		derivedKeys("octavius_audio_lab_process"),
	);
	// expected_epoch is optional and is omitted when the caller has no fence.
	const applyKeys = derivedKeys("octavius_audio_lab_apply");
	assert.ok(applyKeys.includes("expectedEpoch"));
	assert.deepEqual(
		Object.keys(calls[1].args ?? {}).sort(),
		applyKeys.filter((key) => key !== "expectedEpoch"),
	);
	await client.apply({
		nativePath: "/p/assets/take.wav",
		inMs: 1200,
		outMs: 4200,
		state: {},
		displayName: "take (Cleaned).wav",
		expectedEpoch: "42",
	});
	assert.deepEqual(Object.keys(calls[2].args ?? {}).sort(), applyKeys);
	assert.equal(calls[2].args?.expectedEpoch, "42");
	assert.ok(
		derivedKeys("octavius_audio_lab_process").includes("fxState"),
		"Rust signature must still require fx_state",
	);
});

test("off-shell legs resolve null", async () => {
	const nullInvoke: NativeInvoke = () => null;
	const client = createNativeAudioLabClient(nullInvoke);
	assert.equal(await client.process({ nativePath: "/x.wav", state: {} }), null);
	assert.equal(await client.apply({ nativePath: "/x.wav", state: {} }), null);
});
