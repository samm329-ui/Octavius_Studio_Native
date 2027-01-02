import assert from "node:assert/strict";
import { test } from "node:test";
import { nativeAiTest } from "./ai-native-fixture";
/**
 * media-workflow.test.ts — Octavius Media Workflow v1 (M1–M5).
 *
 * The workflow layer consumes the frozen research/acquisition subsystem and
 * the existing timeline path. These tests pin the contract:
 *
 * M1: presentation is a pure projection — evidence in, cards out, and the
 *     availability hint never claims an acquisition verdict.
 * M2: the selection queue walks in order, counts unique assets, pauses
 *     (never retries) on requires_human, and reports honest partials.
 * M3: library confirmation reads native rows; mirroring moves no bytes.
 * M4: placement delegates to the existing add_to_timeline path.
 * M5: a scripted mixed-outcome chain proves the whole wiring.
 *
 * Frozen-boundary pins: unknown URLs are rejected before any call, human
 * gates are never retried, and no workflow code invents a media URL.
 */
import {
	type AcquisitionReportLike,
	type CandidateCard,
	confirmLibraryAssets,
	createSelectionIntent,
	mirrorNativeRow,
	presentCandidates,
	runAcquisitionQueue,
	terminalUserLine,
	workflowUserMessage,
} from "../src/features/editor/ai/tools/media-workflow";

const POOL = [
	"https://pixabay.com/videos/city-skyline-1/",
	"https://www.vecteezy.com/free-videos/city-skyline",
	"https://pexels.com/video/city-skyline-9/",
	"https://coverr.co/stock-video-footage/city-skyline",
];

function presented(): CandidateCard[] {
	return presentCandidates(
		[
			{
				sourceUrl: POOL[0],
				title: "City skyline aerial",
				sourceDomain: "pixabay.com",
				previewUrl: "https://pixabay.com/thumb.jpg",
				observedVideo: true,
				durationMs: 21_000,
				width: 3840,
				height: 2160,
				aspectRatio: "16:9",
				license: "terms stated at https://pixabay.com/license/",
			},
			{
				sourceUrl: POOL[1],
				title: "City skyline collection",
				sourceDomain: "vecteezy.com",
			},
			{
				sourceUrl: POOL[2],
				title: "City skyline",
				sourceDomain: "pexels.com",
				previewUrl: "https://pexels.com/thumb.jpg",
				observedImageOnly: true,
			},
			{
				sourceUrl: POOL[3],
				title: "City skyline",
				sourceDomain: "coverr.co",
				observedVideo: true,
			},
		],
		{ requestedAssets: 3, blockedDomains: ["pexels.com"] },
	).cards;
}

function report(
	terminal: string,
	extra: Partial<AcquisitionReportLike> = {},
): AcquisitionReportLike {
	return { terminal, ...extra };
}

// ── M1 ───────────────────────────────────────────────────────────

test("M1: evidence projects to cards with hints, never verdicts", () => {
	const cards = presented();
	assert.equal(cards.length, 4);
	const byUrl = new Map(cards.map((c) => [c.sourceUrl, c]));
	assert.equal(byUrl.get(POOL[0])?.evidenceStatus, "observed_video");
	assert.equal(byUrl.get(POOL[0])?.availabilityHint, "likely_importable");
	assert.equal(byUrl.get(POOL[1])?.evidenceStatus, "no_observed_media");
	assert.equal(byUrl.get(POOL[1])?.availabilityHint, "page_only");
	// A blocked domain is a verification hint from measured state, not a
	// decision: the wall still belongs to research/resume.
	assert.equal(byUrl.get(POOL[2])?.knownHumanGate, true);
	assert.equal(byUrl.get(POOL[2])?.availabilityHint, "needs_verification");
	assert.equal(byUrl.get(POOL[3])?.availabilityHint, "likely_importable");
	assert.equal(byUrl.get(POOL[0])?.durationLabel, "00:21");
	assert.equal(byUrl.get(POOL[0])?.resolutionLabel, "3840×2160");
	assert.equal(byUrl.get(POOL[0])?.aspectRatio, "16:9");
	assert.ok(
		byUrl.get(POOL[0])?.licenseLine?.includes("pixabay.com/license"),
		"the card must carry the page's own terms statement",
	);
	assert.ok(
		byUrl.get(POOL[0])?.userLine.includes("00:21"),
		`measured facts must reach the user line: ${byUrl.get(POOL[0])?.userLine}`,
	);
	// A card with no measurements must not invent any.
	assert.equal(byUrl.get(POOL[1])?.detailsLine, "");
	assert.ok(!byUrl.get(POOL[1])?.userLine.includes("unknown"));
	for (const card of cards) {
		assert.ok(
			!card.userLine.includes("imported") &&
				!card.userLine.includes("will import"),
			`hint must not claim an outcome: ${card.userLine}`,
		);
	}
});

test("M1: duplicates collapse and empty input is honest", () => {
	const { cards, presentedCount } = presentCandidates(
		[
			{ sourceUrl: POOL[0], observedVideo: true },
			{ sourceUrl: POOL[0], observedVideo: true },
		],
		{ requestedAssets: 1 },
	);
	assert.equal(cards.length, 1);
	assert.equal(presentedCount, 1);
});

test("M1: selection binds to the pool — unknown URLs rejected, order kept", () => {
	const cards = presented();
	const intent = createSelectionIntent(cards, [POOL[3], POOL[0], POOL[3]], 3);
	assert.deepEqual(
		intent.orderedSelections.map((s) => s.sourceUrl),
		[POOL[3], POOL[0]],
	);
	assert.equal(intent.requestedAssets, 3);
	assert.throws(
		() => createSelectionIntent(cards, ["https://evil.example/clip.mp4"], 1),
		/WORKFLOW_UNKNOWN_CANDIDATE/,
		"a URL that was never presented must be rejected, never fetched",
	);
	assert.throws(
		() => createSelectionIntent(cards, [], 1),
		/WORKFLOW_EMPTY_SELECTION/,
	);
});

test("M1: browser_media_present performs zero native calls", async () => {
	const calls: string[] = [];
	const priorWindow = (globalThis as Record<string, unknown>).window;
	(globalThis as Record<string, unknown>).window = {
		__TAURI_INTERNALS__: {
			invoke: async (cmd: string) => {
				calls.push(cmd);
				return null;
			},
			transformCallback: () => 1,
			unregisterCallback: () => {},
		},
	};
	const { buildMediaWorkflowTools } = await import(
		"../src/features/editor/ai/tools/media-workflow"
	);
	const tools = buildMediaWorkflowTools() as Record<string, any>;
	const output = await tools.browser_media_present.execute({
		candidates: [{ sourceUrl: POOL[0], observedVideo: true }],
		requestedAssets: 1,
	});
	assert.equal(calls.length, 0, "presentation must not touch native");
	assert.equal(output.ok, true);
	assert.equal(output.cards.length, 1);
	(globalThis as Record<string, unknown>).window = priorWindow;
});

// ── M2 ───────────────────────────────────────────────────────────

test("M2: mixed queue fulfills in order and stops at requested", async () => {
	const calls: string[] = [];
	const acquire = async (input: { sourceUrl: string }) => {
		calls.push(input.sourceUrl);
		if (input.sourceUrl === POOL[0])
			return report("imported", { asset_id: "asset-1" });
		if (input.sourceUrl === POOL[1])
			return report("unsupported", {
				failure: { unsupported: { reason: "no direct media URL" } },
			});
		return report("imported", { asset_id: "asset-2" });
	};
	const progress = await runAcquisitionQueue(
		{ acquire: acquire as any },
		"research-1",
		createSelectionIntent(presented(), [POOL[0], POOL[1], POOL[3], POOL[2]], 2),
	);
	assert.deepEqual(calls, [POOL[0], POOL[1], POOL[3]]);
	assert.equal(progress.status, "fulfilled");
	assert.equal(progress.assets.length, 2);
	assert.equal(progress.skipped.length, 1);
	assert.equal(progress.skipped[0]?.terminal, "unsupported");
	assert.deepEqual(progress.progressLines, [
		progress.assets[0]
			? terminalUserLine("imported", POOL[0], false, null)
			: "",
		progress.skipped[0]?.userLine ?? "",
		terminalUserLine("imported", POOL[3], false, null),
	]);
	assert.ok(progress.userMessage.includes("2 of 2"));
	assert.ok(!progress.userMessage.includes("unsupported"));
});

test("M2: requires_human pauses the queue — never retried, never skipped past", async () => {
	const calls: string[] = [];
	const acquire = async (input: { sourceUrl: string }) => {
		calls.push(input.sourceUrl);
		if (input.sourceUrl === POOL[0])
			return report("imported", { asset_id: "asset-1" });
		return report("requires_human", {
			failure: { requires_human: { reason: "cloudflare challenge" } },
		});
	};
	const intent = createSelectionIntent(
		presented(),
		[POOL[0], POOL[2], POOL[3]],
		3,
	);
	const paused = await runAcquisitionQueue(
		{ acquire: acquire as any },
		"research-1",
		intent,
	);
	assert.equal(paused.status, "awaiting_human");
	assert.deepEqual(calls, [POOL[0], POOL[2]]);
	assert.deepEqual(paused.awaitingHuman?.remainingSourceUrls, [POOL[3]]);
	assert.deepEqual(paused.progressLines, [
		terminalUserLine("imported", POOL[0], false, null),
		paused.awaitingHuman?.userLine ?? "",
	]);
	assert.ok(paused.userMessage.includes("1 of 3"));
	// After takeover + verified resume, the remainder continues — the gate
	// itself is never re-acquired.
	const resumed = await runAcquisitionQueue(
		{
			acquire: (async (input: { sourceUrl: string }) => {
				calls.push(`resume:${input.sourceUrl}`);
				return report("imported", { asset_id: "asset-9" });
			}) as any,
		},
		"research-1",
		{
			requestedAssets: 3 - paused.assets.length,
			orderedSelections: (paused.awaitingHuman?.remainingSourceUrls ?? []).map(
				(sourceUrl) => ({ sourceUrl, mediaKind: "video" as const }),
			),
		},
	);
	assert.deepEqual(calls, [POOL[0], POOL[2], `resume:${POOL[3]}`]);
	assert.equal(resumed.assets.length, 1);
	assert.ok(!calls.includes(`${POOL[2]}:retry`));
});

test("M2: reused bytes count once and create no duplicates", async () => {
	const progress = await runAcquisitionQueue(
		{
			acquire: (async (input: { sourceUrl: string }) =>
				report("imported", {
					asset_id: "asset-same",
					reused_asset_id: input.sourceUrl === POOL[1] ? "asset-same" : null,
				})) as any,
		},
		"research-1",
		createSelectionIntent(presented(), [POOL[0], POOL[1]], 2),
	);
	assert.equal(progress.assets.length, 1);
	assert.equal(progress.assets[0]?.reused, false);
	assert.equal(progress.status, "partial");
	assert.ok(progress.userMessage.includes("1 of 2"));
});

test("M2: unknown terminals are recorded honestly and moved past", async () => {
	const progress = await runAcquisitionQueue(
		{
			acquire: (async () => report("imported", {})) as any,
		},
		"research-1",
		createSelectionIntent(presented(), [POOL[0]], 1),
	);
	assert.equal(progress.skipped[0]?.terminal, "imported_without_asset");
	assert.equal(progress.status, "partial");
});

test("M2: user lines never leak internal codes", () => {
	for (const terminal of [
		"imported",
		"requires_human",
		"unsupported",
		"discarded",
		"acquisition_failed",
		"validation_failed",
	]) {
		const line = terminalUserLine(terminal, POOL[0], false, null);
		assert.ok(!line.includes("AcquisitionState"), terminal);
		assert.ok(!line.includes("RESEARCH_"), terminal);
	}
	assert.ok(
		workflowUserMessage({
			requestedAssets: 3,
			assets: [],
			skipped: [],
			awaitingHuman: null,
			status: "partial",
			fulfillment: null,
			progressLines: [],
			userMessage: "",
		}).includes("0 of 3"),
	);
});

// ── M3 ───────────────────────────────────────────────────────────

test("M3: library confirmation reads rows; off-shell is unverified, not absent", async () => {
	const rows = [{ id: "asset-1" }, { id: "asset-2" }];
	const confirmed = await confirmLibraryAssets(
		async () => rows as any,
		["asset-1", "asset-3"],
	);
	assert.deepEqual(confirmed, {
		confirmed: ["asset-1"],
		missing: ["asset-3"],
		unverified: false,
	});
	const offShell = await confirmLibraryAssets(async () => null, ["asset-1"]);
	assert.deepEqual(offShell, {
		confirmed: [],
		missing: ["asset-1"],
		unverified: true,
	});
});

test("M3: mirroring maps a probed row; unknown kinds and bad probes refuse", () => {
	const row = {
		id: "lib-1",
		name: "clip.mp4",
		kind: "video",
		duration: "0:04",
		dimensions: "1920×1080",
		path: "C:\\media\\clip.mp4",
		size: "1 MB",
		size_bytes: 1024,
	};
	const probe = {
		duration_ms: 4000,
		width: 1920,
		height: 1080,
		fps: 30,
		error: null,
	};
	const mirrored = mirrorNativeRow(row, probe);
	assert.ok(!("error" in mirrored));
	if (!("error" in mirrored)) {
		assert.equal(mirrored.asset.id, "lib-1");
		assert.equal(mirrored.asset.nativePath, row.path);
		assert.equal(mirrored.upload.duration, 4);
		assert.equal(mirrored.upload.nativePath, row.path);
	}
	assert.ok(
		"error" in mirrorNativeRow({ ...row, kind: "blend" }, probe),
		"an unknown kind must refuse, never guess",
	);
	assert.ok(
		"error" in mirrorNativeRow(row, { ...probe, error: "unreadable" }),
		"an unprobed row must refuse",
	);
});

nativeAiTest("M3: a confirmed acquisition lands in the Agent Browser folder", async (store) => {
	const ROW_ID = "m3-acquire-lib-1";
	const SOURCE = "https://example.com/m3-clip";
	const priorWindow = window;
	const testWindow = {
		dispatchEvent: () => true,
		__TAURI_INTERNALS__: {
			invoke: async (cmd: string, args?: unknown) => {
				if (cmd === "octavius_browser_research_acquire")
					return {
						terminal: "imported",
						asset_id: ROW_ID,
						reused_asset_id: null,
						fulfillment: null,
					};
				if (cmd === "octavius_get_media")
					return [
						{
							id: ROW_ID,
							name: "m3-clip.mp4",
							kind: "video",
							duration: "0:04",
							dimensions: "1920×1080",
							path: "C:\\media\\m3-clip.mp4",
							size: "1 MB",
							size_bytes: 1024,
						},
					];
				if (cmd === "octavius_probe_media")
					return {
						path: "C:\\media\\m3-clip.mp4",
						kind: "video",
						duration_ms: 4000,
						width: 1920,
						height: 1080,
						fps: 30,
						error: null,
					};
				return (priorWindow as any).__TAURI_INTERNALS__.invoke(cmd, args);
			},
			transformCallback: () => 1,
			unregisterCallback: () => {},
		},
	};
	Object.defineProperty(globalThis, "window", { configurable: true, value: testWindow });
	const { buildMediaWorkflowTools } = await import(
		"../src/features/editor/ai/tools/media-workflow"
	);
	const engine = await import("../src/features/editor/engine");
	const tools = buildMediaWorkflowTools() as Record<string, any>;
	const output = await tools.browser_media_acquire.execute({
		taskId: "task-m3",
		selections: [{ sourceUrl: SOURCE, mediaKind: "video" }],
		presentedSourceUrls: [SOURCE],
		requestedAssets: 1,
	});
	assert.equal(output.ok, true, JSON.stringify(output).slice(0, 300));
	assert.deepEqual(output.library.confirmed, [ROW_ID]);
	assert.equal(output.mirrored, 1);
	const state = engine.engineStore.getState();
	assert.ok(
		(state.folders ?? []).some(
			(folder: any) => folder.name === "Agent Browser",
		),
		"the acquired clip must be grouped, not left at the library root",
	);
	const upload = (state.uploads ?? []).find((item: any) => item.id === ROW_ID);
	assert.ok(
		upload,
		"the confirmed native row must be mirrored for the Media panel",
	);
	assert.equal(
		upload?.folderId,
		"agent-browser",
		"the mirror must carry the Agent Browser grouping",
	);
	Object.defineProperty(globalThis, "window", { configurable: true, value: priorWindow });
});

// ── M4 ───────────────────────────────────────────────────────────

test("M4: place refuses assets the libraries do not hold", async () => {
	const priorWindow = (globalThis as Record<string, unknown>).window;
	(globalThis as Record<string, unknown>).window = {
		__TAURI_INTERNALS__: {
			invoke: async (cmd: string) => {
				if (cmd === "octavius_get_media") return [];
				return null;
			},
			transformCallback: () => 1,
			unregisterCallback: () => {},
		},
	};
	const { buildMediaWorkflowTools } = await import(
		"../src/features/editor/ai/tools/media-workflow"
	);
	const tools = buildMediaWorkflowTools() as Record<string, any>;
	const before = Object.keys(
		(await import("../src/features/editor/engine")).engineStore.getState()
			.clips ?? {},
	).length;
	const output = await tools.browser_media_place.execute({
		assetRef: "no-such-asset",
		targetTrackId: "V1",
		placement: "end",
	});
	assert.equal(output.ok, false);
	assert.match(String(output.error ?? ""), /not found/i);
	const after = Object.keys(
		(await import("../src/features/editor/engine")).engineStore.getState()
			.clips ?? {},
	).length;
	assert.equal(after, before, "a refused place must not create clips");
	(globalThis as Record<string, unknown>).window = priorWindow;
});

nativeAiTest("M4: place mirrors once, delegates to the existing path, verifies", async (store) => {
	const ROW_ID = "m4-lib-image-1";
	const priorWindow = window;
	const testWindow = {
		dispatchEvent: () => true,
		__TAURI_INTERNALS__: {
			invoke: async (cmd: string, args?: unknown) => {
				if (cmd === "octavius_get_media")
					return [
						{
							id: ROW_ID,
							name: "still.png",
							kind: "image",
							duration: "",
							dimensions: "640×360",
							path: "C:\\media\\still.png",
							size: "1 MB",
							size_bytes: 1024,
						},
					];
				if (cmd === "octavius_probe_media")
					return {
						path: "C:\\media\\still.png",
						kind: "image",
						duration_ms: 4000,
						width: 640,
						height: 360,
						fps: null,
						sample_rate: null,
						channels: null,
						hash: null,
						error: null,
					};
				return (priorWindow as any).__TAURI_INTERNALS__.invoke(cmd, args);
			},
			transformCallback: () => 1,
			unregisterCallback: () => {},
		},
	};
	Object.defineProperty(globalThis, "window", { configurable: true, value: testWindow });
	const engine = await import("../src/features/editor/engine");
	const tracks = Object.values(engine.engineStore.getState().tracks ?? {});
	const videoTrack = tracks.find((t: any) => t.type === "video") as
		| { id: string }
		| undefined;
	assert.ok(videoTrack, "an empty project must carry a video track");
	const trackId = videoTrack.id;
	const { buildMediaWorkflowTools } = await import(
		"../src/features/editor/ai/tools/media-workflow"
	);
	const tools = buildMediaWorkflowTools() as Record<string, any>;
	const countRows = () => {
		const s = engine.engineStore.getState();
		return {
			uploads: (s.uploads ?? []).filter((u: any) => u.id === ROW_ID).length,
			assets: (s.mediaAssets ?? []).filter((a: any) => a.id === ROW_ID).length,
		};
	};
	const first = await tools.browser_media_place.execute({
		assetRef: ROW_ID,
		targetTrackId: trackId,
		placement: "end",
	});
	assert.equal(first.ok, true, JSON.stringify(first).slice(0, 300));
	assert.equal(first.verified, true);
	assert.equal(first.mirrored, true);
	assert.ok(first.clipId, "a clip must land on the timeline");
	const landed = engine.engineStore.getState().clips[first.clipId];
	assert.equal(landed?.trackId, trackId);
	const afterFirst = countRows();
	assert.deepEqual(afterFirst, { uploads: 1, assets: 1 });
	// Placing the same asset again resolves the mirror — no second row.
	const second = await tools.browser_media_place.execute({
		assetRef: ROW_ID,
		targetTrackId: trackId,
		placement: "end",
	});
	assert.equal(second.ok, true);
	assert.equal(second.mirrored, false);
	assert.deepEqual(countRows(), { uploads: 1, assets: 1 });
	Object.defineProperty(globalThis, "window", { configurable: true, value: priorWindow });
});

// ── M5: scripted end-to-end chain ─────────────────────────────────
const M5_POOL = [
	"https://pixabay.com/videos/m5-a/",
	"https://www.vecteezy.com/free-videos/m5-b",
	"https://pexels.com/video/m5-c/",
	"https://cdn.example/m5-d.png",
];

function m5Presented(): CandidateCard[] {
	return presentCandidates(
		[
			{
				sourceUrl: M5_POOL[0],
				title: "M5 A",
				sourceDomain: "pixabay.com",
				observedVideo: true,
			},
			{ sourceUrl: M5_POOL[1], title: "M5 B", sourceDomain: "vecteezy.com" },
			{
				sourceUrl: M5_POOL[2],
				title: "M5 C",
				sourceDomain: "pexels.com",
				observedVideo: true,
			},
			{
				sourceUrl: M5_POOL[3],
				title: "M5 D",
				sourceDomain: "cdn.example",
				observedVideo: true,
			},
		],
		{ requestedAssets: 2, blockedDomains: ["pexels.com"] },
	).cards;
}

nativeAiTest("M5: mixed-outcome chain — import, skip-next, human pause, resume, library, timeline", async (store) => {
	const acquireCalls: Array<{ sourceUrl: string; mediaKind: string }> = [];
	const acquire = async (input: {
		sourceUrl: string;
		mediaKind: "video" | "image";
	}) => {
		acquireCalls.push({
			sourceUrl: input.sourceUrl,
			mediaKind: input.mediaKind,
		});
		switch (input.sourceUrl) {
			case M5_POOL[0]:
				return report("imported", { asset_id: "m5-asset-a" });
			case M5_POOL[1]:
				return report("unsupported", {
					failure: { unsupported: { reason: "no direct media URL" } },
				});
			case M5_POOL[2]:
				return report("requires_human", {
					failure: { requires_human: { reason: "challenge" } },
				});
			default:
				return report("imported", { asset_id: "m5-asset-d" });
		}
	};

	// Request 2 clips, select 4: the selection pool is the fallback budget.
	const intent = createSelectionIntent(
		m5Presented(),
		[
			{ sourceUrl: M5_POOL[0], mediaKind: "video" },
			{ sourceUrl: M5_POOL[1], mediaKind: "video" },
			{ sourceUrl: M5_POOL[2], mediaKind: "video" },
			{ sourceUrl: M5_POOL[3], mediaKind: "image" },
		],
		2,
	);
	const first = await runAcquisitionQueue(
		{ acquire: acquire as any },
		"research-m5",
		intent,
	);
	// A imported, B unsupported→next, C requires_human→pause. D untouched.
	assert.equal(first.status, "awaiting_human");
	assert.deepEqual(
		acquireCalls.map((c) => c.sourceUrl),
		[M5_POOL[0], M5_POOL[1], M5_POOL[2]],
	);
	assert.deepEqual(first.awaitingHuman?.remainingSourceUrls, [M5_POOL[3]]);
	assert.ok(first.userMessage.includes("1 of 2"));

	// Takeover + explicit confirmation + verified resume happen outside the
	// queue (human-owned). The queue then continues with the remainder only.
	const resumed = await runAcquisitionQueue(
		{ acquire: acquire as any },
		"research-m5",
		{
			requestedAssets: 2 - first.assets.length,
			orderedSelections: (first.awaitingHuman?.remainingSourceUrls ?? []).map(
				(sourceUrl) => ({ sourceUrl, mediaKind: "image" as const }),
			),
		},
	);
	assert.equal(resumed.status, "fulfilled");
	assert.deepEqual(
		acquireCalls.map((c) => c.sourceUrl),
		[M5_POOL[0], M5_POOL[1], M5_POOL[2], M5_POOL[3]],
		"the gate is continued past, never retried",
	);
	assert.ok(
		resumed.userMessage.includes("1 of 1"),
		"the resumed leg reports its own remainder; the caller composes the overall 2 of 2",
	);

	// M3: both assets confirm against the native library.
	const priorWindow = window;
	const testWindow = {
		dispatchEvent: () => true,
		__TAURI_INTERNALS__: {
			invoke: async (cmd: string, args?: unknown) => {
				if (cmd === "octavius_get_media")
					return [
						{
							id: "m5-asset-a",
							name: "a.mp4",
							kind: "video",
							duration: "",
							dimensions: "",
							path: "C:\\media\\a.mp4",
							size: "",
							size_bytes: 10,
						},
						{
							id: "m5-asset-d",
							name: "d.png",
							kind: "image",
							duration: "",
							dimensions: "640×360",
							path: "C:\\media\\d.png",
							size: "",
							size_bytes: 10,
						},
					];
				if (cmd === "octavius_probe_media")
					return {
						duration_ms: 4000,
						width: 640,
						height: 360,
						fps: null,
						error: null,
					};
				return (priorWindow as any).__TAURI_INTERNALS__.invoke(cmd, args);
			},
			transformCallback: () => 1,
			unregisterCallback: () => {},
		},
	};
	Object.defineProperty(globalThis, "window", { configurable: true, value: testWindow });
	const { confirmLibraryAssets: confirm } = await import(
		"../src/features/editor/ai/tools/media-workflow"
	);
	const library = await confirm(
		() =>
			(
				(globalThis as Record<string, unknown>).window as any
			).__TAURI_INTERNALS__.invoke("octavius_get_media"),
		["m5-asset-a", "m5-asset-d"],
	);
	assert.deepEqual(library.confirmed, ["m5-asset-a", "m5-asset-d"]);

	// M4: the image leg places through the existing path and verifies.
	// Explicit time: an earlier test's image clip occupies this track, and
	// image clips do not count toward track ends (existing path semantics).
	const { buildMediaWorkflowTools } = await import(
		"../src/features/editor/ai/tools/media-workflow"
	);
	const tools = buildMediaWorkflowTools() as Record<string, any>;
	const engine = await import("../src/features/editor/engine");
	const videoTrack = Object.values(
		engine.engineStore.getState().tracks ?? {},
	).find((t: any) => t.type === "video") as { id: string } | undefined;
	assert.ok(videoTrack);
	const trackId = videoTrack.id;
	const placed = await tools.browser_media_place.execute({
		assetRef: "m5-asset-d",
		targetTrackId: trackId,
		placement: "time",
		dropTimeMs: 9000,
	});
	assert.equal(placed.ok, true, JSON.stringify(placed).slice(0, 300));
	assert.equal(placed.verified, true);
	assert.ok(placed.clipId);
	Object.defineProperty(globalThis, "window", { configurable: true, value: priorWindow });
});

// ── tool-surface pins ────────────────────────────────────────────

test("workflow tools: approval matches the mutation", async () => {
	const { requiresApproval } = await import(
		"../src/features/editor/ai/tools/approval-policy"
	);
	assert.equal(requiresApproval("browser_media_present"), false);
	assert.equal(requiresApproval("browser_media_acquire"), false);
	assert.equal(
		requiresApproval("browser_media_place"),
		true,
		"timeline placement needs approval like every timeline mutation",
	);
	const { buildMediaWorkflowTools } = await import(
		"../src/features/editor/ai/tools/media-workflow"
	);
	const tools = buildMediaWorkflowTools() as Record<string, any>;
	const shape = tools.browser_media_acquire.inputSchema?.jsonSchema?.properties
		? Object.keys(tools.browser_media_acquire.inputSchema.jsonSchema.properties)
		: [];
	assert.deepEqual(shape.sort(), [
		"presentedSourceUrls",
		"requestedAssets",
		"selections",
		"taskId",
	]);
});

test("workflow tools: reachable in research mode via deep_browser", async () => {
	const { planActiveTools } = await import(
		"../src/features/editor/ai/tools/capability-planner"
	);
	const names = planActiveTools(
		"Find me 3 good city skyline clips and bring them into Octavius.",
		null,
	);
	for (const id of [
		"browser_media_present",
		"browser_media_acquire",
		"browser_media_place",
	]) {
		assert.ok(names.includes(id), `research mode must offer ${id}`);
	}
	const { TOOL_PROFILES } = await import(
		"../src/features/editor/ai/tools/capability-planner"
	);
	for (const id of [
		"browser_media_present",
		"browser_media_acquire",
		"browser_media_place",
	]) {
		assert.ok(
			(TOOL_PROFILES.deep_browser as readonly string[]).includes(id),
			`deep_browser must carry ${id}`,
		);
	}
});
