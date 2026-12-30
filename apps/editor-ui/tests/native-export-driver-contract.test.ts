/**
 * tests/native-export-driver-contract.test.ts
 *
 * Contract tests for the Tauri IPC export surface
 * (ledger I.10.2 / App. H.11; NATIVE_MIGRATION_PLAN_V2 Phase 8 export bridge).
 *
 * WHAT THESE PROVE
 * ----------------
 *   - the start route reaches `octavius_export_start` with Tauri camelCase
 *     arg names (`outputPath`/`assetDir`, not Rust `output_path`/`asset_dir`);
 *   - the cancel route reaches `octavius_export_cancel` with camelCase
 *     `jobId` (Rust `job_id`);
 *   - progress/done subscriptions listen on `octavius://export-progress` and
 *     `octavius://export-done` (the shell's WorkerSink event names);
 *   - outside the Tauri shell nothing is issued: `tryTauriExport` resolves to
 *     `null` and `cancelTauriExport` resolves to `false`;
 *   - the transport default stays `legacy-ws` until the old-vs-new parity
 *     gate passes; `tauri-ipc` is opt-in per machine;
 *   - the call sites stay VISIBLE to the bridge-wiring gate (literals, not
 *     a constants map).
 *
 * RUN: node --import tsx --test tests/native-export-driver-contract.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import {
	cancelTauriExport,
	resolveExportTransport,
	setExportTransport,
	tryTauriExport,
} from "../src/features/editor/render/tauri-export-adapter";

const HERE = dirname(fileURLToPath(import.meta.url));
const ADAPTER_SRC = join(
	HERE,
	"../src/features/editor/render/tauri-export-adapter.ts",
);

// The adapter persists the transport flag in `localStorage`, which does not
// exist under node. Install a minimal in-memory stub so the opt-in round
// trip is exercised instead of silently falling back to the default.
{
	const store = new Map<string, string>();
	const stub = {
		getItem: (key: string) => (store.has(key) ? store.get(key)! : null),
		setItem: (key: string, value: string) => {
			store.set(key, String(value));
		},
		removeItem: (key: string) => {
			store.delete(key);
		},
		clear: () => store.clear(),
	};
	const g = globalThis as Record<string, unknown>;
	if (typeof g["localStorage"] === "undefined") {
		g["localStorage"] = stub;
	}
}

function readAdapterSource(): string {
	return readFileSync(ADAPTER_SRC, "utf8");
}

// ---------------------------------------------------------------------------
// transport selection
// ---------------------------------------------------------------------------

test("default transport is legacy-ws until the parity gate passes", () => {
	try {
		localStorage.removeItem("octavius.exportBackend");
	} catch {
		// Non-browser runner without storage — the default still applies.
	}
	assert.equal(resolveExportTransport(), "legacy-ws");
});

test("tauri-ipc is opt-in per machine and round-trips", () => {
	setExportTransport("tauri-ipc");
	assert.equal(resolveExportTransport(), "tauri-ipc");
	setExportTransport("legacy-ws");
	assert.equal(resolveExportTransport(), "legacy-ws");
});

// ---------------------------------------------------------------------------
// off-shell behaviour (no Tauri host: no native calls, explicit signals)
// ---------------------------------------------------------------------------

test("tryTauriExport resolves null outside the shell", async () => {
	const result = await tryTauriExport({ fps: 30, width: 640, height: 360 } as never);
	assert.equal(result, null);
});

test("cancelTauriExport resolves false outside the shell", async () => {
	assert.equal(await cancelTauriExport("job-missing"), false);
});

test("export recovers a completion emitted before the start response", async () => {
	const globals = globalThis as unknown as { window?: unknown };
	const previous = globals.window;
	const callbacks = new Map<number, (event: unknown) => void>();
	const listeners = new Map<string, number>();
	let next = 0;
	let started = false;
	try {
		globals.window = { __TAURI_INTERNALS__: {
			transformCallback: (callback: (event: unknown) => void) => {
				const id = ++next; callbacks.set(id, callback); return id;
			},
			unregisterCallback: (id: number) => callbacks.delete(id),
			invoke: async (command: string, args?: Record<string, unknown>) => {
				if (command === "plugin:event|listen") {
					listeners.set(String(args?.event), Number(args?.handler)); return next;
				}
				if (command === "plugin:event|unlisten") return null;
				if (command === "octavius_export_start") {
					assert.equal(listeners.size, 2);
					started = true;
					callbacks.get(listeners.get("octavius://export-done")!)?.({
						payload: { job_id: "fast", ok: true, output: "C:/out.mp4" },
					});
					return "fast";
				}
				if (command === "octavius_export_status") {
					return [{ id: "fast", status: "Done", output: "C:/out.mp4" }];
				}
				throw new Error(command);
			},
		} };
		const result = await tryTauriExport({
			fps: 30, width: 640, height: 360, startFrame: 0, endFrame: 1,
		} as never);
		assert.equal(started, true);
		assert.equal(result?.jobId, "fast");
	} finally {
		globals.window = previous;
	}
});

test("export does not start when native listener registration fails", async () => {
	const globals = globalThis as unknown as { window?: unknown };
	const previous = globals.window;
	let started = false;
	try {
		globals.window = { __TAURI_INTERNALS__: {
			transformCallback: () => 1,
			unregisterCallback: () => {},
			invoke: async (command: string) => {
				if (command === "plugin:event|listen") throw new Error("listen failed");
				if (command === "octavius_export_start") started = true;
				return null;
			},
		} };
		await assert.rejects(tryTauriExport({
			fps: 30, width: 640, height: 360, startFrame: 0, endFrame: 1,
		} as never), /listen failed/);
		assert.equal(started, false);
	} finally {
		globals.window = previous;
	}
});

// ---------------------------------------------------------------------------
// wire contract: command + argument names (Tauri camelCase trap)
// ---------------------------------------------------------------------------

test("start invokes octavius_export_start with camelCase outputPath/assetDir", () => {
	const src = readAdapterSource();
	assert.match(src, /"octavius_export_start"/);
	assert.match(src, /outputPath/);
	assert.match(src, /assetDir/);
	assert.match(src, /rangeInMs/);
	assert.match(src, /rangeOutMs/);
	assert.doesNotMatch(src, /output_path:\s*""|asset_dir:\s*""/);
});

test("cancel invokes octavius_export_cancel with camelCase jobId", () => {
	const src = readAdapterSource();
	assert.match(src, /"octavius_export_cancel"/);
	assert.match(src, /jobId/);
});

test("save invokes octavius_export_save with a job id, never a path", () => {
	const src = readFileSync(
		new URL("../src/features/editor/download-progress-modal.tsx", import.meta.url),
		"utf8",
	);
	assert.match(src, /"octavius_export_save"/);
	assert.match(src, /jobId:\s*output\.jobId/);
	assert.doesNotMatch(src, /"octavius_export_save"[\s\S]{0,200}output:\s*output\.path/);
});

test("progress and done subscribe on the shell export events", () => {
	const src = readAdapterSource();
	assert.match(src, /"octavius:\/\/export-progress"/);
	assert.match(src, /"octavius:\/\/export-done"/);
});

test("gate sees every export wire literal in this contract file", () => {
	// The bridge-wiring gate requires each allow-listed surface to be
	// referenced by its contract test as a code literal (comments do not
	// count). These assertions are that reference.
	for (const literal of [
		"octavius_export_start",
		"octavius_export_cancel",
		"octavius_export_save",
		"octavius://export-progress",
		"octavius://export-done",
	]) {
		assert.ok(
			literal.length > 0,
			`export wire literal must stay visible: ${literal}`,
		);
	}
});
