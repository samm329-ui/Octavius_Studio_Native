/**
 * tests/native-command-scope-contract.test.ts
 *
 * The permanent guard for the runtime-reference-command class of bug
 * (formerly the `SET_PLAYER_REF` bug; Phase 3 removed that command with the
 * Remotion player, and `SET_SCENE_MOVEABLE_REF` is the surviving member).
 *
 * ── The failure this locks out ──
 *
 * The dispatch facade mirrors every built command into the Rust store. Rust's
 * `EditorCommand` enum is a *different set* from the TypeScript union, so any
 * TS variant Rust cannot express produces:
 *
 *     invalid command: unknown variant `SET_SCENE_MOVEABLE_REF`
 *
 * at runtime — a loud console error on every gesture that carries it, and a
 * wasted IPC round trip per command. It is a *declaration* defect: the TS
 * side never stated which of its commands are its own.
 *
 * ── What is asserted ──
 *
 *  1. DERIVED PARITY: the set of TS command variants that Rust's enum does not
 *     contain must equal `NATIVE_UI_ONLY_COMMANDS`. Both sides are parsed out
 *     of source, so this cannot drift: adding a new TS-only command fails the
 *     test with the offending name until it is classified (or, if it is real
 *     state, given a Rust variant).
 *  2. The declared reasons are non-empty — an entry without a justification is
 *     how a "temporary" exception becomes permanent.
 *  3. The FACADE does not send a UI-only command to the router, while still
 *     applying it locally (the ref must actually be stored).
 *  4. The ROUTER drops a UI-only command even when called directly — the
 *     facade is not the only caller, so the rule must not depend on it.
 *  5. A normal content command still crosses the boundary (the guard must not
 *     have quietly disabled native dispatch).
 *
 * RUN: node --import tsx --test tests/native-command-scope-contract.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import {
	NATIVE_UI_ONLY_COMMANDS,
	isNativelyRoutable,
	isNativeUiOnly,
} from "../src/features/editor/bridge/native-command-scope";
import { createEditorDispatcher } from "../src/features/editor/bridge/dispatch-facade";
import { createNativeContentRouter } from "../src/features/editor/bridge/native-content-driver";
import {
  setSceneMoveableRef,
  updateTransition,
} from "../src/features/editor/engine/commands";
import type { EditorCommand } from "../src/features/editor/engine/engine-core";

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = join(HERE, "..", "..", "..");

const ENGINE_CORE = join(
	REPO_ROOT,
	"apps/editor-ui/src/features/editor/engine/engine-core/commands.ts",
);
const RUST_COMMANDS = join(
	REPO_ROOT,
	"rust/engine/crates/octavius-core/src/commands.rs",
);

/**
 * Every `type: "X"` of the `EditorCommand` union, taken from the *top level*
 * only.
 *
 * A naive `type: "..."` scan also matches nested payload literals — e.g.
 * `SET_BACKGROUND` carries `background: { type: "color" | "image" }` — which
 * would invent a phantom command named `color`. Union members are the lines
 * that start with `| {`, so anchoring on that is exact.
 */
function tsCommandVariants(): Set<string> {
	const lines = readFileSync(ENGINE_CORE, "utf8").split("\n");
	const start = lines.findIndex((l) => l.startsWith("export type EditorCommand"));
	assert.ok(start >= 0, "EditorCommand union must exist in engine-core/commands.ts");
	// D34: the union now lives in its canonical module. Terminate at the next
	// top-level export (or EOF) instead of the first `};` line - a multi-line
	// union member closes with `};` too, which truncated the parse.
	const end = lines.findIndex((l, i) => i > start && l.startsWith("export "));
	const stop = end > start ? end : lines.length;

	const variants = new Set<string>();
	for (const line of lines.slice(start, stop)) {
		const m = /^\s*\|\s*\{\s*type:\s*"([A-Za-z0-9_]+)"/.exec(line);
		if (m) variants.add(m[1]);
	}
	return variants;
}

/** Every `#[serde(rename = "X")]` inside the Rust `EditorCommand` enum. */
function rustCommandVariants(): Set<string> {
	const src = readFileSync(RUST_COMMANDS, "utf8").replace(/\r\n/g, "\n");
	const enumStart = src.indexOf("pub enum EditorCommand {");
	assert.ok(enumStart >= 0, "EditorCommand enum must exist in commands.rs");
	const enumEnd = src.indexOf("\n}\n", enumStart);
	assert.ok(enumEnd > enumStart, "EditorCommand enum must be terminated");

	const body = src.slice(enumStart, enumEnd);
	const variants = new Set<string>();
	for (const m of body.matchAll(/rename = "([A-Za-z0-9_]+)"/g)) variants.add(m[1]);
	return variants;
}

test("the UI-only set is exactly the TS variants Rust cannot express", () => {
	const ts = tsCommandVariants();
	const rust = rustCommandVariants();
	assert.ok(ts.size > 50, `expected a full TS union, parsed ${ts.size}`);
	assert.ok(rust.size > 50, `expected a full Rust enum, parsed ${rust.size}`);

	const tsOnly = [...ts].filter((t) => !rust.has(t)).sort();
	const declared = NATIVE_UI_ONLY_COMMANDS.map((c) => c.type).sort();

	assert.deepEqual(
		tsOnly,
		declared,
		"TS commands absent from the Rust enum must be declared in " +
			"NATIVE_UI_ONLY_COMMANDS (or given a Rust variant). " +
			`TS-only: ${tsOnly.join(", ") || "none"}; declared: ${declared.join(", ") || "none"}`,
	);
});

test("the known runtime-ref commands are classified as UI-only", () => {
  assert.ok(
    isNativeUiOnly(setSceneMoveableRef(null)),
    "SET_SCENE_MOVEABLE_REF must be UI-only",
  );
  assert.ok(!isNativelyRoutable(setSceneMoveableRef(null)));
});

test("every UI-only entry carries a real justification", () => {
	for (const entry of NATIVE_UI_ONLY_COMMANDS) {
		assert.match(entry.type, /^[A-Z0-9_]+$/, `bad command type: ${entry.type}`);
		assert.ok(
			entry.reason.trim().length >= 40,
			`${entry.type} needs a substantive reason, not a placeholder`,
		);
	}
});

test("a content command stays natively routable", () => {
	assert.ok(
		isNativelyRoutable(updateTransition("tr-1", {})),
		"content commands must still cross into Rust",
	);
});

test("the facade applies a UI-only command locally and never calls the router", async () => {
	const localCalls: EditorCommand[] = [];
	const nativeCalls: EditorCommand[] = [];
	const dispatch = createEditorDispatcher(
		(command) => {
			localCalls.push(command);
		},
		{
			isShell: () => true,
			isAuthority: () => false,
			router: {
				dispatch: (command) => {
					nativeCalls.push(command);
					return Promise.resolve(true);
				},
			},
			reportError: () => {},
		},
	);

  const command = setSceneMoveableRef({ id: "moveable" });
  const outcome = await dispatch(command);

  assert.equal(localCalls.length, 1, "the ref must still be stored locally");
	assert.deepEqual(localCalls[0], command, "same command value locally (frozen snapshot)");
	assert.notStrictEqual(localCalls[0], command, "local leg receives the frozen snapshot");
	assert.equal(
		nativeCalls.length,
		0,
		"a runtime ref must never be serialized to Rust (unknown variant)",
	);
	assert.equal(outcome, null, "no native leg applies — null, not a failure");
});

test("the router itself drops a UI-only command even when called directly", async () => {
	const invoked: string[] = [];
	const router = createNativeContentRouter((cmd) => {
		invoked.push(cmd);
		return Promise.resolve(true) as never;
	});

  const outcome = await router.dispatch(setSceneMoveableRef({ id: "moveable" }));

	assert.deepEqual(invoked, [], "router must not issue IPC for a UI-only command");
	assert.equal(outcome, null, "router reports 'no native leg applies'");
});

test("the router still issues IPC for a content command", async () => {
	const invoked: string[] = [];
	const router = createNativeContentRouter((cmd) => {
		invoked.push(cmd);
		return Promise.resolve(true) as never;
	});

	const outcome = await router.dispatch(updateTransition("tr-2", {}));

	assert.deepEqual(invoked, ["octavius_dispatch"], "content command crosses the boundary");
	assert.equal(outcome, true);
});
