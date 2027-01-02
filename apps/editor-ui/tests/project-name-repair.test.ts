import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";

import { createEditorDispatcher } from "../src/features/editor/bridge/dispatch-facade";
import { createEmptyProject, type EditorCommand } from "../src/features/editor/engine/engine-core";
import { clearAll, setCanvas, setFps } from "../src/features/editor/engine/commands";
import { loadProjectFromStorage, PROJECT_STORAGE_KEY, saveProjectToStorage } from "../src/features/editor/layout/editor-storage";
import { NewProjectDialog } from "../src/features/editor/menu-adoption/dialogs";
import { acceptProjectName } from "../src/features/editor/project-name-action";
import { ProjectNameLabel } from "../src/features/editor/project-name-label";
import { ProjectionTransactions } from "../src/features/editor/bridge/native-projection-transactions";
import type { ProjectEnvelope } from "../src/features/editor/bridge/native-content-driver";

function withMemoryStorage<T>(run: (storage: Storage) => T): T {
	const data = new Map<string, string>();
	const storage: Storage = {
		get length() { return data.size; },
		clear: () => data.clear(),
		getItem: (key) => data.get(key) ?? null,
		key: (index) => [...data.keys()][index] ?? null,
		removeItem: (key) => { data.delete(key); },
		setItem: (key, value) => { data.set(key, String(value)); },
	};
	const original = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
	Object.defineProperty(globalThis, "localStorage", { configurable: true, value: storage });
	try { return run(storage); }
	finally {
		if (original) Object.defineProperty(globalThis, "localStorage", original);
		else delete (globalThis as { localStorage?: Storage }).localStorage;
	}
}

test("accepted names send one trimmed native command", async () => {
	const native: EditorCommand[] = [];
	const projection = new ProjectionTransactions<ProjectEnvelope>({
		read: async () => ({ fence: { epoch: "test", revision: 0 }, project: {} }), apply: () => {}, generation: () => 0,
		switching: () => false, report: () => {},
	});
	let pending: Promise<boolean | null> | null = null;
	const dispatch = createEditorDispatcher(() => {
		throw new Error("Content must not execute locally");
	}, {
		projection,
		isShell: () => true, isAuthority: () => true,
		router: { dispatch: async (command) => { native.push(command); return true; } },
		reportError: () => undefined,
	});
	const send = (command: EditorCommand) => { pending = dispatch(command); };
	assert.equal(acceptProjectName("  Customer Cut  ", send), true);
	assert.equal(await pending, true);
	assert.deepEqual(native, [{ type: "SET_PROJECT_NAME", payload: { name: "Customer Cut" } }]);
	assert.equal(acceptProjectName(" \t ", send), false);
	assert.equal(native.length, 1);
});

test("project names survive storage and render in the navbar", () => {
	withMemoryStorage((storage) => {
		const project = { ...createEmptyProject(), name: "Daily Review" };
		assert.deepEqual(saveProjectToStorage(project), { ok: true });
		assert.equal(loadProjectFromStorage().name, "Daily Review");
		assert.equal(JSON.parse(storage.getItem(PROJECT_STORAGE_KEY) ?? "{}").name, "Daily Review");
		const html = renderToStaticMarkup(createElement(ProjectNameLabel, { name: project.name }));
		assert.match(html, /data-project-name=""/);
		assert.match(html, /Daily Review/);
	});
});

test("project settings rejects a whitespace-only name before confirmation", () => {
	// D3-ROUTE: the legacy adoption ProjectSettingsDialog was retired; the
	// canonical settings dialog (name-only editor) carries the same guard.
	// Radix portals do not render under renderToStaticMarkup, so pin the
	// guard at source level (same style as menu-adoption wiring tests).
	const canonical = readFileSync(join(import.meta.dirname, "../src/features/editor/settings/project-settings-dialog.tsx"), "utf8");
	assert.match(canonical, /Project name cannot be empty/);
	assert.match(canonical, /disabled=\{Boolean\(nameError\)\}/);
	assert.match(canonical, /if \(nameError\) return;/);
	const newHtml = renderToStaticMarkup(createElement(NewProjectDialog, {
		onClose: () => undefined, onConfirm: () => undefined,
	}));
	assert.match(newHtml, /Untitled Project/);
});
