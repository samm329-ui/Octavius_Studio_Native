/**
 * Contract for the Source Monitor (plan Phase 1):
 *  - panel files exist; visibility/menu/genie plumbing carries the key
 *  - dual-monitor layout: Source top-left before Preview, Project bottom-left
 *  - canvas is stream-selectable without losing the Program literals
 *  - preview-context admission is keyed per monitor (program default intact)
 *  - Project panel double-click opens in Source (not Add-to-timeline)
 *  - every octavius_source_* command is allowlisted before wiring
 *
 * Run: node --import tsx --test tests/source-monitor-contract.test.ts
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, resolve } from "node:path";

const HERE = dirname(fileURLToPath(import.meta.url));
const SRC = resolve(HERE, "../src");
const read = (...parts: string[]) => readFileSync(resolve(SRC, ...parts), "utf8");

test("source monitor panel files exist", () => {
	for (const f of [
		"SourceMonitor.tsx",
		"source-monitor-store.ts",
		"source-monitor-model.ts",
	]) {
		assert.ok(
			existsSync(resolve(SRC, "features/editor/panels/source-monitor", f)),
			`missing panels/source-monitor/${f}`,
		);
	}
});

test("sourceMonitor visibility key is wired through the layout plumbing", () => {
	for (const rel of [
		["features", "editor", "panel-visibility-context.tsx"],
		["features", "editor", "layout", "genie-panel.tsx"],
		["features", "editor", "panels", "panel-animation-layer.tsx"],
		["features", "editor", "menu-bar.tsx"],
	]) {
		const text = read(...rel);
		assert.ok(text.includes("sourceMonitor"), `${rel.join("/")} must reference sourceMonitor`);
	}
	const storage = read("features", "editor", "menu-adoption", "workspace-storage.ts");
	assert.match(storage, /PANEL_KEYS.*sourceMonitor/, "sourceMonitor is a live workspace key");
});

test("top row starts Source | Preview; bottom stays Project | Timeline", () => {
	const areas = read("features", "editor", "layout", "editor-areas.tsx");
	const main = areas.split("export const SceneContainer")[0];
	const sourceIdx = main.indexOf('id="sourceMonitor"');
	const previewIdx = main.indexOf('id="preview"');
	const metersIdx = main.indexOf('id="audioMeters"');
	assert.ok(sourceIdx >= 0, "source monitor panel mounted in MainWorkspace");
	assert.ok(previewIdx > sourceIdx, "Program preview sits right of Source");
	// Audio meters panel may or may not be mounted (it was removed by a
	// concurrent layout edit after Phase 1); when present it must sit
	// right of Preview.
	if (metersIdx >= 0) {
		assert.ok(metersIdx > previewIdx, "Audio meters sit right of Preview when mounted");
	}
	assert.match(main, /<SourceMonitor \/>/);
	assert.match(main, /<Scene ref=\{sceneRef\} \/>/);
	assert.match(main, /<ProjectPanel \/>/);
	assert.match(main, /<Timeline \/>/);
});

test("canvas keeps the Program literals and gains the source stream", () => {
	const canvas = read("features", "editor", "player", "webgpu-preview-canvas.tsx");
	for (const literal of [
		"octavius_preview_attach_stream",
		"octavius_preview_detach_stream",
		"octavius_preview_ack",
		"octavius_preview_fetched",
		"octavius_source_attach_stream",
		"octavius_source_detach_stream",
		"octavius_source_ack",
		"octavius_source_fetched",
	]) {
		assert.ok(canvas.includes(`"${literal}"`), `canvas must reference ${literal}`);
	}
	assert.match(canvas, /stream\?: MonitorBindingKey/);
	assert.match(canvas, /setActiveBinding\(binding, bindingKey\)/);
	assert.match(canvas, /clearPreviewAuthority\(bindingKey\)/);
});

test("preview-context admission is keyed per monitor with SourceLive known", () => {
	const ctx = read("features", "editor", "player", "preview-context.ts");
	assert.match(ctx, /SourceLive: 5/);
	assert.match(ctx, /type MonitorBindingKey = "program" \| "source"/);
	assert.match(ctx, /SOURCE_PRODUCERS/);
	assert.match(ctx, /key: MonitorBindingKey = "program"/);
});

test("project panel double-click opens in Source, Add stays explicit", () => {
	const panel = read("features", "editor", "panels", "project-panel.tsx");
	assert.match(panel, /useSourceMonitorStore\.getState\(\)\.openSource\(file\.id, file\.fileName\)/);
	assert.ok(
		panel.includes('label: "Open in Source Monitor"'),
		"context menu gains Open in Source Monitor",
	);
	assert.ok(panel.includes('label: "Add to timeline"'), "Add to timeline remains explicit");
});

test("drag-to-open is wired (pointer drag + file drop)", () => {
	const panel = read(
		"features", "editor", "panels", "source-monitor", "SourceMonitor.tsx",
	);
	assert.match(panel, /pointerMediaDragSession\.getSnapshot\(\)/, "internal drag drop opens in Source");
	assert.match(panel, /handleFileUpload\(files\)/, "file drop imports then opens in Source");
	assert.match(panel, /openSource\(id, name\)/, "drop resolves to the same openSource entry point as double-click");
});

test("phase 3 edit wiring is present (insert/overwrite/drag)", () => {
	const edit = read(
		"features", "editor", "panels", "source-monitor", "source-edit.ts",
	);
	assert.match(edit, /planInsertCommands/, "insert goes through the pure planner");
	assert.match(edit, /planOverwriteCommands/, "overwrite reuses the drag-resolution planner");
	assert.match(edit, /submitOwnedNativeBatch\(/, "native placement is one fenced batch");
	assert.match(edit, /captureOwnedEditSnapshot\(/, "the edit is bound to its project");
	assert.doesNotMatch(edit, /batchBegin|beginBatch|replayRecordedBatch/);
	const panel = read(
		"features", "editor", "panels", "source-monitor", "SourceMonitor.tsx",
	);
	assert.match(panel, /insertSelection\(\)/, "Insert button/key wired");
	assert.match(panel, /overwriteSelection\(\)/, "Overwrite button/key wired");
	assert.match(panel, /MEDIA_DRAG_MIME/, "drag handles emit the media drag payload");
	assert.match(panel, /SourcePatchingPanel/, "patching UI mounted");
	const drop = read("features", "editor", "timeline", "timeline-media-drop.ts");
	assert.match(drop, /streamKind/, "timeline drop honors streamKind");
});

test("every octavius_source_* command is in the bridge allowlist", () => {
	const allow = readFileSync(
		resolve(HERE, "../../../verify/bridge-wiring-allowlist.json"),
		"utf8",
	);
	for (const cmd of [
		"octavius_source_open",
		"octavius_source_close",
		"octavius_source_play",
		"octavius_source_pause",
		"octavius_source_seek",
		"octavius_source_step_frame",
		"octavius_source_status",
		"octavius_source_attach_stream",
		"octavius_source_detach_stream",
		"octavius_source_ack",
		"octavius_source_fetched",
	]) {
		assert.ok(allow.includes(`"${cmd}"`), `${cmd} must be allowlisted`);
	}
});
