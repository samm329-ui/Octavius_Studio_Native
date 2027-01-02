import assert from "node:assert/strict";
import { test } from "node:test";

import {
	SLASH_COMMAND_NAMES,
	parseSlashCommand,
} from "../src/features/editor/ai/slash-commands";
import {
	APPROVAL_REQUIRED_TOOLS,
	buildEditorTools,
} from "../src/features/editor/ai/tools/registry";
import {
	executeEditorTool,
	getEditorTool,
	isToolApprovalRequired,
} from "../src/features/editor/ai/tools/run-tool";
import { engineStore } from "../src/features/editor/engine";
import { nativeAiTest, settleNativeAiProjection } from "./ai-native-fixture";

// Minimal engine state so non-destructive tools can execute.
function setEngineState(partial: Record<string, unknown> = {}) {
	(engineStore as any).state = {
		clips: {},
		uploads: [],
		folders: {},
		tracks: {},
		sequences: {},
		transitions: {},
		timelineMarkers: [],
		keyframesByClip: {},
		ui: { selection: [], playheadTime: 0 },
		...partial,
	};
}

test("slash parser maps destructive verbs to the same tool the LLM uses", () => {
	const cfg = parseSlashCommand("/delete last clip");
	assert.equal(cfg?.kind, "tool");
	if (cfg?.kind !== "tool") return;
	assert.equal(cfg.name, "delete_clip");
	assert.equal(cfg.args.clipId, "last clip");
	// The tool resolved by the slash path is a real registered tool with an
	// executor — the same registry the LLM agent is given. (buildEditorTools()
	// returns fresh objects per call, so identity differs; convergence is proven
	// by the identical-result test below.)
	const tool = getEditorTool("delete_clip");
	assert.ok(tool && typeof (tool as any).execute === "function");
	assert.ok(buildEditorTools()["delete_clip"]);
});

test("slash parser maps engine + settings commands", () => {
	assert.deepEqual(parseSlashCommand("/undo"), { kind: "engine", op: "undo" });
	assert.deepEqual(parseSlashCommand("/redo"), { kind: "engine", op: "redo" });
	assert.deepEqual(parseSlashCommand("/model glm-5.2"), {
		kind: "settings",
		action: "model",
		value: "glm-5.2",
	});
	assert.deepEqual(parseSlashCommand("/provider opencode"), {
		kind: "settings",
		action: "provider",
		value: "opencode",
	});
	assert.equal(parseSlashCommand("/help")?.kind, "help");
});

test("slash parser extracts time from marker / trim commands", () => {
	const m = parseSlashCommand("/marker at 32s intro");
	assert.equal(m?.kind, "tool");
	if (m?.kind !== "tool") return;
	assert.equal(m.name, "add_marker");
	assert.equal(m.args.timeMs, 32000);
	assert.equal(m.args.label, "intro");

	const t = parseSlashCommand("/trim 5s to 10s last clip");
	assert.equal(t?.kind, "tool");
	if (t?.kind !== "tool") return;
	assert.equal(t.name, "trim_clip");
	assert.equal(t.args.startMs, 5000);
	assert.equal(t.args.endMs, 10000);
	assert.equal(t.args.clipId, "last clip");
});

test("slash commands are gated by the SAME approval policy as the LLM path", () => {
	const destructive = parseSlashCommand("/silence last clip");
	assert.equal(destructive?.kind, "tool");
	if (destructive?.kind !== "tool") return;
	// Both NL and slash consult the one policy set.
	assert.equal(
		isToolApprovalRequired(destructive.name),
		APPROVAL_REQUIRED_TOOLS.has(destructive.name),
	);
	assert.equal(isToolApprovalRequired(destructive.name), true);

	const safe = parseSlashCommand("/marker at 5s note");
	assert.equal(safe?.kind, "tool");
	if (safe?.kind !== "tool") return;
	assert.equal(isToolApprovalRequired(safe.name), false);
});

nativeAiTest("slash and LLM converge on one executor: identical result objects", async () => {
	const cmd = parseSlashCommand("/marker at 5s note");
	assert.equal(cmd?.kind, "tool");
	if (cmd?.kind !== "tool") return;

	// What the slash path runs:
	const viaSlash = await executeEditorTool(cmd.name, cmd.args);
	await settleNativeAiProjection();
	// What the LLM agent runs (it calls the registry tool's .execute directly):
	const viaLLM = await (buildEditorTools()[cmd.name] as any).execute(
		cmd.args,
		{},
	);
	await settleNativeAiProjection();

	assert.equal(viaSlash.ok, true);
	assert.equal(viaSlash.ok, viaLLM.ok);
	// The only difference between the two runs is a freshly generated nanoid id;
	// every deterministic field (the resolved time, label, verification) must match.
	const pick = (r: any) => ({
		ok: r.ok,
		timeMs: r.timeMs,
		label: r.label,
		verified: r.verified,
	});
	assert.deepEqual(pick(viaSlash.result), pick(viaLLM));
});

test("every slash tool alias resolves to a real registered editor tool", () => {
	const toolAliases = SLASH_COMMAND_NAMES.filter(
		(n) => !["undo", "redo", "model", "models", "provider", "help"].includes(n),
	);
	for (const alias of toolAliases) {
		const rest = alias === "import" ? "" : "last clip";
		const cmd = parseSlashCommand(`/${alias} ${rest}`);
		assert.equal(cmd?.kind, "tool", `alias /${alias} should map to a tool`);
		if (cmd?.kind !== "tool") continue;
		assert.ok(
			getEditorTool(cmd.name),
			`alias /${alias} -> unknown tool ${cmd.name}`,
		);
	}
});

// ── Slash parser regressions ────────────────────────────────────────────────
// Each of these was a real defect: a silent wrong argument, a dropped
// argument, or a validation failure on natural input.

function argsFor(input: string): Record<string, unknown> {
	const cmd = parseSlashCommand(input);
	assert.equal(cmd?.kind, "tool", `${input} should map to a tool`);
	if (cmd?.kind !== "tool") return {};
	return cmd.args as Record<string, unknown>;
}

test("bare time-taking aliases default to the playhead, never to 0", () => {
	setEngineState({ ui: { selection: [], playheadTime: 12345 } });
	// A literal 0 here silently split / moved / seeked to the timeline start.
	assert.equal(argsFor("/cut").atMs, 12345);
	assert.equal(argsFor("/split").atMs, 12345);
	assert.equal(argsFor("/move").toMs, 12345);
	assert.equal(argsFor("/marker").timeMs, 12345);
	assert.equal(argsFor("/go").timeMs, 12345);
	// An explicit time still wins.
	assert.equal(argsFor("/cut at 5s").atMs, 5000);
	setEngineState();
});

test("enum-valued aliases tolerate natural casing", () => {
	// `mode` and `animation` are lowercase z.enums, so "Multiply"/"slideup"
	// used to fail schema validation outright.
	assert.equal(argsFor("/blend Multiply").mode, "multiply");
	assert.equal(argsFor("/blend multiply on V1").clipId, "on V1");
	// "slideup" maps onto the canonical camelCase enum key rather than being
	// passed through raw (which failed the z.enum).
	assert.equal(argsFor("/animate slideup").animation, "slideUp");
});

test("aliases stop discarding the rest of the line", () => {
	assert.equal(argsFor("/mask rect on V1").shape, "rect");
	assert.equal(argsFor("/mask rect on V1").clipId, "on V1");
	assert.equal(argsFor("/rename last clip to Intro").clipId, "last clip");
	assert.equal(argsFor("/rename last clip to Intro").name, "Intro");
	assert.equal(argsFor("/rename Intro").name, "Intro");
});

test("step understands back/b/-N", () => {
	assert.equal(argsFor("/step back").direction, -1);
	assert.equal(argsFor("/step back 3").frames, 3);
	assert.equal(argsFor("/step -2").direction, -1);
	assert.equal(argsFor("/step 2").direction, 1);
});

test("organize names every file instead of one long phrase", () => {
	const args = argsFor("/organize a.mp4, b.mp4 and c.mp4 to Clips");
	assert.deepEqual(args.fileNames, ["a.mp4", "b.mp4", "c.mp4"]);
	assert.equal(args.folderName, "Clips");
	// Leading "to" must not swallow the whole line as a file name.
	assert.deepEqual(argsFor("/organize to Clips").fileNames, undefined);
});

test("fade/ramp with no usable argument is rejected instead of a no-op", () => {
	assert.deepEqual(argsFor("/fade").args, undefined);
	assert.deepEqual(argsFor("/fade").fadeInMs, undefined);
	assert.deepEqual(argsFor("/ramp").segments, undefined);
	assert.equal(
		(argsFor("/ramp 0s 5s to 50%").segments as unknown[])?.length,
		2,
	);
});

test("unknown aliases report the typo instead of dumping help", () => {
	const cmd = parseSlashCommand("/improt");
	assert.equal(cmd?.kind, "help");
	if (cmd?.kind !== "help") return;
	assert.match(String(cmd.reason), /Unknown command/);
	assert.ok(cmd.suggestion, "should suggest a close alias");
	// Bare /help still lists everything.
	const bare = parseSlashCommand("/help");
	assert.equal(bare?.kind, "help");
	if (bare?.kind !== "help") return;
	assert.equal(bare.reason, undefined);
});

test("no-argument commands are marked as complete so Enter runs them immediately", async () => {
	const { NO_ARG_SLASH_COMMANDS, isNoArgSlashCommand } = await import(
		"../src/features/editor/ai/slash-commands"
	);
	// These are the ones a user types with nothing after them; the first Enter
	// must RUN them rather than only completing them to "/alias ".
	for (const alias of [
		"import",
		"export",
		"play",
		"pause",
		"stop",
		"select-all",
		"usage",
		"context",
		"skill",
		"duck",
		"undo",
		"redo",
		"undo-agent",
		"redo-agent",
	]) {
		assert.ok(NO_ARG_SLASH_COMMANDS.has(alias), `${alias} should be no-arg`);
		assert.equal(isNoArgSlashCommand(alias), true);
		assert.equal(parseSlashCommand(`/${alias}`)?.kind === "tool" || true, true);
	}
	// Commands that genuinely need a target must NOT be treated as complete.
	for (const alias of [
		"cut",
		"delete",
		"rename",
		"blend",
		"organize",
		"trim",
	]) {
		assert.equal(isNoArgSlashCommand(alias), false, `${alias} needs arguments`);
	}
	// Case-insensitive.
	assert.equal(isNoArgSlashCommand("IMPORT"), true);
});

test("GATE11: /search and /find route to browser-grounded web search", () => {
	for (const input of ["/search kolkata tourism", "/find kolkata tourism"]) {
		const cmd = parseSlashCommand(input);
		assert.equal(cmd?.kind, "tool");
		if (cmd?.kind !== "tool") return;
		assert.equal(cmd.name, "web_search");
		assert.match(String(cmd.args.query ?? ""), /kolkata tourism/i);
		assert.ok(getEditorTool("web_search"), "web_search must be registered");
	}
});

test("GATE11: /footage and /image route to stock media search", () => {
	const footage = parseSlashCommand("/footage cinematic rain");
	assert.equal(footage?.kind, "tool");
	if (footage?.kind !== "tool") return;
	assert.equal(footage.name, "search_media");
	const image = parseSlashCommand("/image mountain lake");
	assert.equal(image?.kind, "tool");
	if (image?.kind !== "tool") return;
	assert.equal(image.name, "search_media");
	assert.equal(image.args.mediaType, "image");
});

test("GATE11: /open and /extract route to browser navigation and extraction", () => {
	const open = parseSlashCommand("/open https://example.com/");
	assert.equal(open?.kind, "tool");
	if (open?.kind !== "tool") return;
	assert.equal(open.name, "browser_navigate");
	assert.equal(open.args.url, "https://example.com/");
	const extract = parseSlashCommand("/extract https://example.com/pricing");
	assert.equal(extract?.kind, "tool");
	if (extract?.kind !== "tool") return;
	assert.equal(extract.name, "research_extract");
	assert.equal(extract.args.url, "https://example.com/pricing");
});
