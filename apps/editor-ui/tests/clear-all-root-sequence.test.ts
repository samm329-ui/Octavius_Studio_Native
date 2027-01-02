/**
 * TL-D1: CLEAR_ALL must leave the project structurally valid.
 *
 * The reducer used to empty `sequences` while keeping `rootSequenceId`, so
 * ADD_TRACK bailed and SET_CANVAS/SET_FPS silently did nothing (a New Project
 * could not be configured), and the invalid project was autosaved over the
 * last good session. These tests pin the invariant and the autosave guard.
 *
 * Run with: node --import tsx --test tests/clear-all-root-sequence.test.ts
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { createEmptyProject, createTrack } from "../src/features/editor/engine/engine-core";
import { withNativeTestStore } from "./native-store-probe-fixture";
import { addTrack, clearAll, setCanvas, setFps } from "../src/features/editor/engine/commands";
import {
	PROJECT_STORAGE_KEY,
	saveProjectToStorage,
} from "../src/features/editor/layout/editor-storage";

function memoryStorage(): Storage {
	const data = new Map<string, string>();
	return {
		get length() { return data.size; },
		clear: () => data.clear(),
		getItem: (k) => data.get(k) ?? null,
		key: (i) => [...data.keys()][i] ?? null,
		removeItem: (k) => { data.delete(k); },
		setItem: (k, v) => { data.set(k, String(v)); },
	};
}

function withStorage<T>(impl: Storage, fn: () => T): T {
	const original = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
	Object.defineProperty(globalThis, "localStorage", { value: impl, configurable: true });
	try {
		return fn();
	} finally {
		if (original) Object.defineProperty(globalThis, "localStorage", original);
		else delete (globalThis as { localStorage?: Storage }).localStorage;
	}
}

const requiresNative = { skip: !process.env.OCTAVIUS_STORE_PROBE };

test("CLEAR_ALL keeps the root sequence and the project stays configurable", requiresNative, async () => {
	await withNativeTestStore(async (store) => {
	const root = (await store.project()).rootSequenceId;
	await store.dispatch(clearAll());
	const cleared = await store.project();
	assert.ok(cleared.sequences[root], "the root sequence must survive CLEAR_ALL");
	assert.equal(cleared.sequences[root].trackIds.length, 0, "tracks are cleared");
	assert.equal(Object.keys(cleared.tracks).length, 0);

	// These were silently no-ops after CLEAR_ALL emptied `sequences`.
	await store.dispatch(addTrack(createTrack("video", { name: "V2" })));
	await store.dispatch(setCanvas(640, 480));
	await store.dispatch(setFps(24));

	const after = await store.project();
	assert.equal(Object.keys(after.tracks).length, 1, "ADD_TRACK applies after CLEAR_ALL");
	assert.equal(after.sequences[root].canvas.width, 640, "SET_CANVAS applies after CLEAR_ALL");
	assert.equal(after.sequences[root].canvas.height, 480);
	assert.equal(after.sequences[root].fps, 24, "SET_FPS applies after CLEAR_ALL");
	});
});

test("CLEAR_ALL preserves the existing sequence settings", requiresNative, async () => {
	await withNativeTestStore(async (store) => {
	const root = (await store.project()).rootSequenceId;
	await store.dispatch(setCanvas(800, 600));
	await store.dispatch(setFps(25));
	await store.dispatch(clearAll());
	const seq = (await store.project()).sequences[root];
	assert.equal(seq.canvas.width, 800, "canvas survives a timeline clear");
	assert.equal(seq.canvas.height, 600);
	assert.equal(seq.fps, 25, "fps survives a timeline clear");
	});
});

test("autosave refuses a project whose root sequence is missing", () => {
	const project = createEmptyProject();
	const broken = { ...project, sequences: {} };
	const storage = memoryStorage();
	withStorage(storage, () => {
		const result = saveProjectToStorage(broken);
		assert.equal(result.ok, false, "the save must be reported as failed");
		assert.equal(
			storage.getItem(PROJECT_STORAGE_KEY),
			null,
			"nothing may overwrite the last good autosave",
		);
	});
});

test("autosave still writes a valid project", () => {
	const project = createEmptyProject();
	const storage = memoryStorage();
	withStorage(storage, () => {
		const result = saveProjectToStorage(project);
		assert.equal(result.ok, true);
		assert.ok(storage.getItem(PROJECT_STORAGE_KEY));
	});
});
