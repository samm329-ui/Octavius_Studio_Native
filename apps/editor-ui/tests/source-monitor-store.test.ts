/**
 * Behavioral test for the Source Monitor store's open path with a stubbed
 * Tauri bridge: verifies double-click/drag entry points reach
 * `octavius_source_open` with the asset id and activate the entry.
 * Run: node --import tsx --test tests/source-monitor-store.test.ts
 */
import { after, test } from "node:test";
import assert from "node:assert/strict";
import { withNativeTestStore } from "./native-store-probe-fixture";
import { settleNativeAiProjection } from "./ai-native-fixture";
import { nativeProjectionTransactions } from "../src/features/editor/bridge/native-projection-transactions";

interface Call {
	cmd: string;
	payload: any;
}
const calls: Call[] = [];

after(async () => {
	const { useSourceMonitorStore } = await import(
		"../src/features/editor/panels/source-monitor/source-monitor-store"
	);
	await useSourceMonitorStore.getState().closeAllSources();
});

(globalThis as any).window = {
	location: { search: "", href: "http://localhost/" },
	__TAURI_INTERNALS__: {
		invoke: async (cmd: string, payload: unknown) => {
			calls.push({ cmd, payload });
			if (cmd === "octavius_source_open") {
				return {
					sessionId: "source-1",
					assetId: (payload as any).assetId,
					availability: "online",
					durationMs: 60000,
					fps: 25,
					width: 1920,
					height: 1080,
					generation: 1,
					streams: [],
					positionMs: 0,
					error: null,
				};
			}
			if (cmd === "octavius_source_status") {
				return { attached: true, generation: 1, current: null };
			}
			if (cmd === "octavius_source_seek") {
				return {
					sessionId: "source-1",
					positionMs: (payload as any).positionMs,
					rate: 1,
					playing: false,
					durationMs: 60000,
				};
			}
			return {};
		},
	},
};

test("openSource invokes octavius_source_open and checkpoints native state", { skip: !process.env.OCTAVIUS_STORE_PROBE }, async () => {
	await withNativeTestStore(async (store) => {
	const sourceInvoke = (globalThis as any).window.__TAURI_INTERNALS__.invoke;
	(globalThis as any).window.__TAURI_INTERNALS__.transformCallback = () => 1;
	(globalThis as any).window.__TAURI_INTERNALS__.unregisterCallback = () => {};
	(globalThis as any).window.__TAURI_INTERNALS__.invoke = (cmd: string, args: unknown) =>
		cmd.startsWith("octavius_source_") ? sourceInvoke(cmd, args) : store.invoke(cmd, args as Record<string, unknown>);
	const { useSourceMonitorStore } = await import(
		"../src/features/editor/panels/source-monitor/source-monitor-store"
	);
	const { engineStore } = await import(
		"../src/features/editor/engine/engine-core"
	);
	const previous = engineStore.getState();
	try {
	await store.dispatch({
		type: "ADD_MEDIA_ASSET",
		payload: {
			asset: {
				id: "asset-123",
				name: "ClipA.mp4",
				kind: "video",
			} as any,
		},
	} as any);
	engineStore.replaceProjection(await store.project());
	await useSourceMonitorStore.getState().openSource("asset-123", "ClipA.mp4");
	const open = calls.find((c) => c.cmd === "octavius_source_open");
	assert.ok(open, "octavius_source_open must be invoked");
	assert.equal(open.payload.assetId, "asset-123");
	const state = useSourceMonitorStore.getState();
	assert.equal(state.activeAssetId, "asset-123");
	assert.equal(state.openSources.length, 1);
	assert.equal(state.openSources[0].sessionId, "source-1");
	assert.equal(state.openSources[0].availability, "online");
	// Phase 2: seek then Mark In checkpoints sourceReview (non-undoable
	// dispatch — assert the persisted value landed), and M adds a marker.
	await useSourceMonitorStore.getState().seek(1000);
	useSourceMonitorStore.getState().setInPoint();
	await settleNativeAiProjection();
	const reviewed = (engineStore.getState().mediaAssets ?? []).find(
		(a: any) => a.id === "asset-123",
	);
	assert.equal(reviewed?.sourceReview?.inMs, 1000);
	useSourceMonitorStore.getState().addMarker();
	await settleNativeAiProjection();
	const markers = (engineStore.getState().sourceMarkers ?? []).filter(
		(m: any) => m.assetId === "asset-123",
	);
	assert.equal(markers.length, 1);
	assert.equal(markers[0].positionMs, 1000);
	await useSourceMonitorStore.getState().closeAllSources();
	assert.equal(useSourceMonitorStore.getState().openSources.length, 0);
	} finally {
		nativeProjectionTransactions.reset();
		engineStore.replaceProjection(previous);
		(globalThis as any).window.__TAURI_INTERNALS__.invoke = sourceInvoke;
	}
	});
});
