/**
 * tests/native-readback-contract.test.ts
 *
 * Phase 1 pixel-readback surface contract.
 *
 * THE CONTRACT:
 *   - `readPreviewFrame` issues the literal `octavius_preview_readback` with
 *     no arguments; off-shell it resolves null and issues nothing;
 *   - the shared module decodes base64 RGBA into tight pixels, compacts
 *     padded rows instead of assuming `stride == width * 4`, and carries the
 *     delivery identity (sequence/timestamp/generation/revision) through the
 *     decode so a consumer can prove which monitor frame it analysed;
 *   - frames are memoised by sequence: an unchanged monitor never
 *     re-transfers or re-decodes.
 *
 * RUN: node --import tsx --test tests/native-readback-contract.test.ts
 */

import assert from "node:assert/strict";
import { test } from "node:test";

import type { NativeInvoke } from "../src/features/editor/bridge/native-media-client";
import { createNativeReadbackClient } from "../src/features/editor/bridge/native-readback-client";
import type { PreviewDiagSnapshot } from "../src/features/editor/bridge/native-readback-client";
import type { NativePreviewReadback } from "../src/features/editor/bridge/native-readback-client";
import { clearPreviewAuthority, setActiveBinding } from "../src/features/editor/player/preview-context";
import {
	__resetReadbackMemoForTests,
	decodeReadbackFrame,
	frameToImageData,
	readLatestNativeFrame,
	readExactNativeFrame,
	sampleNativePixel,
} from "../src/features/editor/preview-readback/preview-readback";

interface Call {
	command: string;
	args: Record<string, unknown> | undefined;
}

// Node has no DOM `ImageData`; the contract only needs its data-carrying
// shape, so stub the constructor surface `frameToImageData` uses.
if (
	typeof (globalThis as unknown as { ImageData?: unknown }).ImageData ===
	"undefined"
) {
	(globalThis as unknown as { ImageData?: unknown }).ImageData =
		class ImageData {
			data: Uint8ClampedArray;
			width: number;
			height: number;
			constructor(data: Uint8ClampedArray, width: number, height?: number) {
				this.data = data;
				this.width = width;
				this.height = height ?? 1;
			}
		};
}

function recordingInvoke(calls: Call[], result: unknown = null): NativeInvoke {
	return <T>(command: string, args?: Record<string, unknown>) => {
		calls.push({ command, args });
		return Promise.resolve(result as unknown as T);
	};
}

function bytesToBase64(bytes: Uint8Array): string {
	return Buffer.from(bytes).toString("base64");
}

function tightView(
	sequence: number,
	rgba: Uint8Array,
	width = 2,
	height = 1,
): NativePreviewReadback {
	return {
		frame_index: sequence,
		sequence,
		timestamp_us: 1_000_000,
		generation: 4,
		revision: 9,
		context_id: 1,
		context_kind: 1,
		width,
		height,
		stride: width * 4,
		pixel_format: "rgba8",
		rgba_base64: bytesToBase64(rgba),
	};
}

test("readPreviewFrame issues the literal with no arguments", async () => {
	const calls: Call[] = [];
	const view = tightView(7, new Uint8Array([10, 20, 30, 255, 40, 50, 60, 255]));
	const client = createNativeReadbackClient(recordingInvoke(calls, view));

	assert.deepEqual(await client.readPreviewFrame(), view);
	assert.deepEqual(calls, [
		{ command: "octavius_preview_readback", args: undefined },
	]);
});

test("off-shell the leg resolves null and issues nothing", async () => {
	const calls: Call[] = [];
	const client = createNativeReadbackClient(() => null);

	assert.equal(await client.readPreviewFrame(), null);
	assert.equal(calls.length, 0);
});

test("readPreviewDiag issues the octavius_preview_diag literal with no arguments", async () => {
	const calls: Call[] = [];
	const view: PreviewDiagSnapshot = {
		counters: {
			"diag.worker_state": "waiting",
			"diag.worker_ms_since_progress": "1500",
			"diag.render_requests": "3",
			"diag.ring_published": "1",
			"diag.delivery_takes": "1",
			"diag.last_error": "",
		},
		events: [
			{
				at_ms: 10,
				stage: "worker",
				kind: "wait-enter",
				frame: 0,
				seq: 0,
				gen: 4,
				rev: 1,
				time_us: 0,
				detail: 4,
				message: null,
			},
		],
	};
	const client = createNativeReadbackClient(recordingInvoke(calls, view));

	assert.deepEqual(await client.readPreviewDiag(), view);
	assert.deepEqual(calls, [
		{ command: "octavius_preview_diag", args: undefined },
	]);
});

test("a PANICKED worker state survives the diag leg verbatim", async () => {
	// The whole point of this surface: a worker that unwound is reported as
	// `panicked` with its error, which is indistinguishable from `waiting`
	// unless the state name is carried across the IPC boundary intact.
	const view: PreviewDiagSnapshot = {
		counters: {
			"diag.worker_state": "panicked",
			"diag.last_error": "called `Option::unwrap()` on a `None` value",
		},
		events: [],
	};
	const client = createNativeReadbackClient(recordingInvoke([], view));

	const got = await client.readPreviewDiag();
	assert.equal(got?.counters["diag.worker_state"], "panicked");
	assert.ok(
		(got?.counters["diag.last_error"] ?? "").includes("unwrap()"),
		"the panic message must survive the IPC boundary",
	);
});

test("the diagnostics leg issues its literal and is inert off-shell", async () => {
	const calls: Call[] = [];
	const recording: NativeInvoke = (command, args) => {
		calls.push({ command, args });
		return Promise.resolve({
			nativeClipCount: 0,
			nativeDurationMs: 0,
			blobSrcClips: [],
			nativeSrcClips: 0,
			missingSrcClips: 0,
			playing: false,
			playheadMs: 0,
			previewEnabled: true,
		} as unknown as never);
	};
	const client = createNativeReadbackClient(recording);

	const view = await client.readPreviewDiagnostics();
	assert.equal(calls[0]?.command, "octavius_preview_diagnostics");
	assert.equal(view?.nativeDurationMs, 0);

	const offShell = createNativeReadbackClient(() => null);
	assert.equal(await offShell.readPreviewDiagnostics(), null);
});

test("the audio and decode-diagnosis legs issue their literals", async () => {
	// The two diagnosis surfaces answer "which clip is silent" and "why decode
	// is slow". Both are read/arm only, and both must be inert off-shell —
	// this is also the proof the bridge-wiring gate's allowlist cites.
	const calls: Call[] = [];
	const client = createNativeReadbackClient(recordingInvoke(calls, []));

	assert.deepEqual(await client.readAudioDiagnostics(), []);
	assert.deepEqual(calls[0], {
		command: "octavius_audio_diagnose",
		args: undefined,
	});

	await client.setDecodeDiagnosis(true);
	assert.deepEqual(calls[1], {
		command: "octavius_preview_decode_diagnosis",
		args: { enabled: true },
	});

	const offShell = createNativeReadbackClient(() => null);
	assert.equal(await offShell.readAudioDiagnostics(), null);
	assert.equal(await offShell.setDecodeDiagnosis(false), undefined);
	assert.equal(calls.length, 2, "off-shell legs must issue nothing");
});

test("decode carries delivery identity through to the consumer", () => {
	const decoded = decodeReadbackFrame(
		tightView(11, new Uint8Array([1, 2, 3, 255, 4, 5, 6, 255])),
	);
	assert.equal(decoded.sequence, 11);
	assert.equal(decoded.timestamp_us, 1_000_000);
	assert.equal(decoded.generation, 4);
	assert.equal(decoded.revision, 9);
	assert.equal(decoded.width, 2);
	assert.equal(decoded.height, 1);
	assert.deepEqual(Array.from(decoded.data), [1, 2, 3, 255, 4, 5, 6, 255]);
});

test("decode compacts padded rows instead of assuming tight stride", () => {
	const decoded = decodeReadbackFrame({
		frame_index: 3,
		sequence: 3,
		timestamp_us: 0,
		generation: 0,
		revision: 0,
		context_id: 1,
		context_kind: 1,
		width: 1,
		height: 2,
		stride: 8,
		pixel_format: "rgba8",
		rgba_base64: bytesToBase64(
			new Uint8Array([1, 2, 3, 4, 0, 0, 0, 0, 5, 6, 7, 8, 0, 0, 0, 0]),
		),
	});
	assert.deepEqual(Array.from(decoded.data), [1, 2, 3, 4, 5, 6, 7, 8]);
	assert.deepEqual(
		Array.from(frameToImageData(decoded).data),
		[1, 2, 3, 4, 5, 6, 7, 8],
	);
});

test("sampleNativePixel addresses normalized points and rejects out-of-bounds", () => {
	const decoded = decodeReadbackFrame(
		tightView(1, new Uint8Array([10, 20, 30, 255, 40, 50, 60, 255])),
	);
	assert.deepEqual(sampleNativePixel(decoded, 0.1, 0.5), {
		r: 10,
		g: 20,
		b: 30,
	});
	assert.deepEqual(sampleNativePixel(decoded, 0.9, 0.5), {
		r: 40,
		g: 50,
		b: 60,
	});
	assert.equal(sampleNativePixel(decoded, 1.5, 0.5), null);
	assert.equal(sampleNativePixel(decoded, 0.5, -0.1), null);
});

test("frames memoise by sequence: no re-transfer while the monitor holds", async () => {
	// `readLatestNativeFrame` gates on the shell; stub the injection surface.
	const g = globalThis as unknown as { window?: unknown };
	const savedWindow = g.window;
	g.window = {
		__TAURI_INTERNALS__: {
			invoke: async () => null,
			transformCallback: () => 0,
			unregisterCallback: () => {},
		},
	};
	try {
		__resetReadbackMemoForTests();
		setActiveBinding({ version: 2, context_kind: 1, context_id: 1, generation: 4,
			revision: 9, timebase_num: 30, timebase_den: 1 });
		const calls: Call[] = [];
		const view = tightView(21, new Uint8Array([7, 7, 7, 255, 7, 7, 7, 255]));
		const client = createNativeReadbackClient(recordingInvoke(calls, view));

		const first = await readLatestNativeFrame(client);
		const second = await readLatestNativeFrame(client);
		assert.equal(first?.sequence, 21);
		assert.equal(second, first, "same sequence must return the memoised frame");
		assert.equal(
			calls.filter((c) => c.command === "octavius_preview_readback").length,
			2,
			"the command still issues per call; the decode is what memoises",
		);
		__resetReadbackMemoForTests();
		clearPreviewAuthority();
	} finally {
		g.window = savedWindow;
	}
});

test("readback rejects truncated pixels and retired bindings", async () => {
	assert.throws(() => decodeReadbackFrame(tightView(1, new Uint8Array(7))), /Incomplete/);
	setActiveBinding({ version: 2, context_kind: 1, context_id: 2, generation: 4,
		revision: 9, timebase_num: 30, timebase_den: 1 });
	try {
		const client = createNativeReadbackClient(recordingInvoke([], tightView(1, new Uint8Array(8))));
		const g = globalThis as unknown as { window?: unknown };
		const saved = g.window;
		g.window = { __TAURI_INTERNALS__: { invoke: async () => null } };
		try { assert.equal(await readLatestNativeFrame(client), null); }
		finally { g.window = saved; }
	} finally { clearPreviewAuthority(); __resetReadbackMemoForTests(); }
});

test("exact readback rejects a different sequence and forwards the requested identity", async () => {
  const calls: Call[] = [];
  const client = createNativeReadbackClient(recordingInvoke(calls, tightView(22, new Uint8Array(8))));
  await assert.rejects(readExactNativeFrame(21, client), /STALE_PREVIEW_FRAME/);
  assert.deepEqual(calls[0].args, { expectedSequence: 21 });
});
