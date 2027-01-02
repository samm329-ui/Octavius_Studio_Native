/**
 * tests/native-persistence-contract.test.ts
 *
 * Persistence contract (plan V2 Phase 8: File Save/Save As/Open on the
 * native project store; autosave stays localStorage per the recorded
 * decision until native autosave-to-file is explicitly enabled).
 *
 * THE CONTRACT:
 *   - the persistence client exposes beginProjectIo/saveProject/
 *     saveCurrentProject/loadProject/newProject/getProject/hydrateProject
 *     issuing the literals `octavius_project_io_begin`,
 *     `octavius_project_save`, `octavius_project_save_current`,
 *     `octavius_project_load`, `octavius_new_project`, `octavius_get_project`,
 *     `octavius_project_hydrate`. P0-7: save/load carry an opaque token, never
 *     a filesystem path;
 *   - Save persists the NATIVE store (the authority); unmirrored TS-only edits
 *     are tracked migration debt, not silently merged — see memory log;
 *   - Open hydrates the TS store LOCALLY via LOAD_PROJECT (the Rust reducer
 *     rejects LoadProject by design — full replace handled by the loader),
 *     then re-syncs keyframes + clock;
 *   - File > Save / Save As… / Open Project… are enabled and wired (no longer
 *     dead `disabled: true` chrome);
 *   - off-shell every leg resolves null and issues nothing.
 *
 * TDD: written BEFORE the client/menu wiring exists. Failures prove the gap.
 *
 * RUN: node --import tsx --test tests/native-persistence-contract.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { nativeAiTest } from "./ai-native-fixture";
import { engineStore } from "../src/features/editor/engine/engine-core";
import { hydrateFromNativeProject } from "../src/features/editor/bridge/native-authority-hydrate";

import {
	createNativePersistenceClient,
	type NativeInvoke,
} from "../src/features/editor/bridge/native-persistence-client";

const HERE = dirname(fileURLToPath(import.meta.url));
const MENU_SRC = join(HERE, "../src/features/editor/menu-bar.tsx");
const NAV_SRC = join(HERE, "../src/features/editor/navbar.tsx");
const HYDRATE_SRC = join(
	HERE,
	"../src/features/editor/bridge/native-authority-hydrate.ts",
);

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

test("beginProjectIo issues the literal with the dialog operation and returns a token", async () => {
	const calls: Call[] = [];
	const begun = { token: "opaque-token", display: "p.octavius" };
	const client = createNativePersistenceClient(recordingInvoke(calls, begun));

	assert.deepEqual(await client.beginProjectIo("save"), begun);
	assert.deepEqual(calls, [{ command: "octavius_project_io_begin", args: { operation: "save" } }]);
});

test("saveProject and loadProject send opaque tokens, never paths", async () => {
	const calls: Call[] = [];
	const client = createNativePersistenceClient(recordingInvoke(calls, { path: "/v/p", bytes: 42 }));

	assert.deepEqual(await client.saveProject("opaque-token"), { path: "/v/p", bytes: 42 });
	await client.loadProject("opaque-token");

	assert.deepEqual(calls, [
		{ command: "octavius_project_save", args: { token: "opaque-token" } },
		{ command: "octavius_project_load", args: { token: "opaque-token" } },
	]);
});

test("NAV-01: saveCopyProject issues the copy literal and begin uses the saveCopy operation", async () => {
	const calls: Call[] = [];
	const client = createNativePersistenceClient(recordingInvoke(calls, { path: "/v/copy", bytes: 7 }));

	assert.deepEqual(await client.beginProjectIo("saveCopy"), { path: "/v/copy", bytes: 7 });
	assert.deepEqual(await client.saveCopyProject("copy-token"), { path: "/v/copy", bytes: 7 });
	assert.deepEqual(calls, [
		{ command: "octavius_project_io_begin", args: { operation: "saveCopy" } },
		{ command: "octavius_project_save_copy", args: { token: "copy-token" } },
	]);
});

test("saveCurrentProject/newProject/getProject issue their literals", async () => {
	const calls: Call[] = [];
	const client = createNativePersistenceClient(recordingInvoke(calls, {}));

	await client.saveCurrentProject();
	await client.newProject("Untitled");
	await client.getProject();

	assert.deepEqual(
		calls.map((c) => c.command),
		["octavius_project_save_current", "octavius_new_project", "octavius_get_project"],
	);
	assert.equal(calls[0].args, undefined);
	assert.deepEqual(calls[1].args, { name: "Untitled" });
	assert.equal(calls[2].args, undefined);
});

test("off-shell every leg resolves null and issues nothing", async () => {
	const calls: Call[] = [];
	const client = createNativePersistenceClient(() => null);

	assert.equal(await client.beginProjectIo("open"), null);
	assert.equal(await client.saveProject("opaque-token"), null);
	assert.equal(await client.saveCurrentProject(), null);
	assert.equal(await client.loadProject("opaque-token"), null);
	assert.equal(await client.newProject(), null);
	assert.equal(await client.getProject(), null);
	assert.equal(await client.hydrateProject({ clips: {} }), null);
	assert.equal(calls.length, 0);
});

test("hydrateProject pushes the TS project object under a gate-visible literal", async () => {
	// Boot contract: the editor restores localStorage into the TS store only,
	// so it pushes the identical object here. Single `project` arg (no
	// camelCase renaming surface); rejections propagate (Lock 7).
	const calls: Call[] = [];
	const project = { clips: {}, tracks: {}, name: "boot" };
	const client = createNativePersistenceClient(recordingInvoke(calls, project));

	assert.deepEqual(await client.hydrateProject(project), { project, repairs: [] });
	assert.deepEqual(calls, [{ command: "octavius_project_hydrate", args: { project } }]);
});

test("D6/D10: load/hydrate unwrap the repair envelope the shell returns", async () => {
	// Batch 4: octavius_project_load/hydrate return { project, repairs } so
	// decode-time repairs surface as a user notice. The client unwraps the
	// envelope; a bare project object (older shell/test double) is tolerated
	// as { project, repairs: [] }.
	const envelope = {
		project: { clips: {}, name: "opened" },
		repairs: [
			{ sequenceId: "s1", field: "canvas", original: "missing", repaired: "1080×1920", reason: "fallback" },
		],
	};
	const client = createNativePersistenceClient(recordingInvoke([], envelope));
	assert.deepEqual(await client.loadProject("opaque-token"), envelope);

	const legacy = createNativePersistenceClient(recordingInvoke([], { clips: {} }));
	assert.deepEqual(await legacy.loadProject("opaque-token"), {
		project: { clips: {} },
		repairs: [],
	});
});

test("hydrateProject rejections propagate (never swallowed)", async () => {
	const client = createNativePersistenceClient(<T>() => {
		return Promise.reject(new Error("shape mismatch")) as Promise<T>;
	});
	await assert.rejects(() => client.hydrateProject({}), /shape mismatch/);
});

test("boot hydrates the native store from the restored project", () => {
	// The reload divergence: boot dispatched LOAD_PROJECT to the TS store
	// only, so the shell kept an empty project while the UI showed clips and
	// native preview rendered black with zero skips. The boot effect must push
	// the restored project through hydrateProject (shell-gated; failures are
	// reported, never swallowed).
	const src = readFileSync(
		join(HERE, "../src/features/editor/editor.tsx"),
		"utf8",
	);
	assert.ok(
		src.includes("hydrateProject("),
		"boot must push the restored project to the native store",
	);
	assert.ok(
		src.includes("native boot hydrate failed"),
		"a rejected hydrate must be reported, never swallowed",
	);
});

test("File Save / Save As / Open Project are enabled and wired (not dead chrome)", () => {
	const src = readFileSync(MENU_SRC, "utf8");
	for (const [label, handler] of [
		["Save", "onSave"],
		["Save As…", "onSaveAs"],
		["Open Project…", "onOpen"],
	] as const) {
		const line = src.split("\n").find((l) => l.includes(`label: "${label}"`));
		assert.ok(line, `menu must contain ${label}`);
		assert.ok(!line!.includes("disabled: true"), `${label} must be enabled`);
		assert.ok(
			line!.includes(handler),
			`${label} must call ${handler}`,
		);
	}
});

nativeAiTest("Open adopts native project truth without dispatching LoadProject", async (store) => {
	// octavius_project_load already swapped the native store, so hydration is
	// TS-local ONLY — routing LOAD_PROJECT through the facade would pointlessly
	// round-trip a command the Rust reducer declines (reducer.rs: LoadProject
	// returns false; full replace handled by the loader).
	//
	// The local hydrate sequence lives in ONE helper now (it is the same three
	// legs every native-authority entry point needs), so assert the helper owns
	// them and that Open calls it — asserting the strings in the caller would
	// only ever track where the code is typed, not that it runs.
	const src = readFileSync(NAV_SRC, "utf8");
	assert.ok(
		src.includes("hydrateFromNativeProject"),
		"open must re-adopt Rust truth through the shared hydrate helper",
	);
	const hydrate = readFileSync(HYDRATE_SRC, "utf8");
	assert.ok(hydrate.includes("engineStore.replaceProjection("), "the helper replaces the projection");
	assert.ok(
		hydrate.includes("hydrateFromProject("),
		"the hydrate helper must re-sync the keyframe mirror",
	);
	assert.ok(
		hydrate.includes("syncStoreTruthToNativeClock"),
		"the hydrate helper must re-sync the native clock",
	);
	assert.ok(
		!/engineStore\.dispatch\(\s*\{[^}]*LOAD_PROJECT/.test(src),
		"open must not hand-roll a second local LOAD_PROJECT leg",
	);
	await store.dispatch({ type: "SET_PROJECT_NAME", payload: { name: "Opened native project" } });
	const project = await store.project();
	await hydrateFromNativeProject(project as unknown as Record<string, unknown>);
	assert.equal(engineStore.getState().name, "Opened native project");
});
