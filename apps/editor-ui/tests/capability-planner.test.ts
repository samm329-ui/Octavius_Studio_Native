import assert from "node:assert/strict";
import { test } from "node:test";
import {
	TOOL_PROFILES,
	type ToolProfileId,
	composeToolNames,
	extractPlanningText,
	planActiveTools,
	planCapabilities,
	planRequest,
} from "../src/features/editor/ai/tools/capability-planner";
import {
	SYSTEM_PROMPT,
	buildEditorTools,
} from "../src/features/editor/ai/tools/registry";
import { buildToolsForProfile } from "../src/features/editor/ai/tools/tool-profiles";

const ALL_IDS: ToolProfileId[] = [
	"editor_core",
	"web",
	"deep_browser",
	"media",
	"extract",
	"caption",
	"export",
	"keyframe",
	"color",
	"mask",
	"audio",
	"media_library",
	"vision",
	"sequence",
	"render",
	"help",
];

function profilesOf(
	text: string,
	slash: string | null = null,
): ToolProfileId[] {
	return planCapabilities(text, slash).profiles;
}

test("GATE6-NL: documentary + trailer + timeline composes web + browser + media", () => {
	assert.deepEqual(
		profilesOf(
			"Search the web for a documentary about Indian railways and put the trailer on my timeline.",
		),
		["editor_core", "web", "deep_browser", "media"],
	);
});

test("GATE6-NL: stock footage request is media-only", () => {
	// "stock" is an explicit structured-provider cue: the user named where the
	// footage should come from, so no browser window is granted.
	assert.deepEqual(profilesOf("Find a stock video of Mumbai."), [
		"editor_core",
		"media",
	]);
});

test("GATE6-NL: official website lookup is web (+ interim deep_browser carrier)", () => {
	const plan = planCapabilities(
		"Find the official Kolkata tourism website.",
		null,
	);
	assert.ok(plan.profiles.includes("editor_core"));
	assert.ok(plan.profiles.includes("web"));
	// INTERIM (TODO GATE-8): web_search does not exist yet, so deep_browser
	// carries web intent. This assertion self-retires when web_search lands.
	const registry = buildEditorTools();
	if (!("web_search" in registry)) {
		assert.ok(plan.profiles.includes("deep_browser"));
		assert.ok(plan.reasons.some((r) => r.includes("GATE 8")));
	} else {
		assert.ok(!plan.profiles.includes("deep_browser"));
	}
});

test("GATE6-NL: open site + press kit composes web + browser + extract", () => {
	assert.deepEqual(profilesOf("Open this site and find their press kit."), [
		"editor_core",
		"web",
		"deep_browser",
		"extract",
	]);
});

test("GATE6-NL: pricing table extraction composes web + browser + extract", () => {
	assert.deepEqual(
		profilesOf("Read this webpage and give me the pricing table."),
		["editor_core", "web", "deep_browser", "extract"],
	);
});

test("GATE6-NL: plain edit is editor_core only", () => {
	assert.deepEqual(profilesOf("Make the selected clip 20% slower."), [
		"editor_core",
	]);
});

test("GATE6-NL: caption/transcribe intents compose caption", () => {
	assert.deepEqual(profilesOf("Add captions to this interview."), [
		"editor_core",
		"caption",
	]);
	assert.deepEqual(profilesOf("Transcribe the first clip."), [
		"editor_core",
		"caption",
	]);
});

test("GATE6-NL: export/render intents compose export", () => {
	assert.deepEqual(profilesOf("Export this for YouTube."), [
		"editor_core",
		"export",
	]);
	assert.deepEqual(profilesOf("Render the timeline."), [
		"editor_core",
		"export",
	]);
});

test("GATE6-NL: a generic media request grants BOTH paths for the agent to choose", () => {
	// CONTRACT CHANGE (locked plan 06.1): this used to be media-only. Routing a
	// descriptive request with no stock cue forced the fast provider, so the
	// canonical "Find me some scenic city sunset skyline footage." could never
	// reach the visible browser. The planner is a coarse firewall, not a second
	// LLM: for the agent to choose between structured search and browser
	// research, both must be inside the grant. An explicit stock cue still
	// narrows to the structured path.
	const plan = planCapabilities(
		"Find me a cinematic drone shot of the city at night.",
		null,
	);
	assert.ok(plan.profiles.includes("media"), "fast provider stays available");
	assert.ok(
		plan.profiles.includes("deep_browser"),
		"browser research stays available",
	);
});

test("GATE6-NL: concept question is web, explicit URL is deep_browser", () => {
	const concept = profilesOf("What is color grading?");
	assert.ok(concept.includes("web"));
	const url = profilesOf("Download from https://example.com/file.mp4");
	assert.deepEqual(url, ["editor_core", "web", "deep_browser"]);
});

test("GATE6-NL: empty text is editor_core only", () => {
	assert.deepEqual(profilesOf(""), ["editor_core"]);
	assert.deepEqual(profilesOf("   "), ["editor_core"]);
});

test("GATE6-NL: timeline nouns alone are not media intent", () => {
	// Bare nouns refer to timeline objects; only retrieval context (or a
	// footage modifier) means external media search.
	assert.deepEqual(profilesOf("Trim the clip."), ["editor_core"]);
	// "audio levels" is a MIX intent, so it now composes the audio family
	// (audio DSP, fades, ducking) — it is still not a media-search intent.
	assert.deepEqual(profilesOf("Fix the audio levels."), [
		"editor_core",
		"audio",
	]);
	assert.deepEqual(profilesOf("Export this video."), ["editor_core", "export"]);
	// CONTRACT CHANGE (locked plan 06.1): a generic retrieval with no stock
	// cue now grants BOTH media and deep_browser so the agent can choose
	// between the fast provider and visible browser research. Only an explicit
	// stock-library cue narrows the grant to `media` alone.
	assert.deepEqual(profilesOf("Find clips of ocean waves."), [
		"editor_core",
		"web",
		"deep_browser",
		"media",
	]);
	assert.deepEqual(profilesOf("Download background music for the intro."), [
		"editor_core",
		"web",
		"deep_browser",
		"media",
	]);
});

test("GATE6-SLASH: slash names map to the locked target profiles", () => {
	// INTERIM (TODO GATE-8): web-only slash plans also carry deep_browser
	// until web_search exists — same carrier rule as NL plans.
	const withInterimCarrier = (base: string[]): string[] =>
		"web_search" in buildEditorTools()
			? base
			: [...base.slice(0, 2), "deep_browser", ...base.slice(2)];
	assert.deepEqual(
		profilesOf("", "search"),
		withInterimCarrier(["editor_core", "web"]),
	);
	assert.deepEqual(
		profilesOf("", "find"),
		withInterimCarrier(["editor_core", "web"]),
	);
	assert.deepEqual(profilesOf("", "footage"), [
		"editor_core",
		"web",
		"deep_browser",
		"media",
	]);
	assert.deepEqual(profilesOf("", "image"), [
		"editor_core",
		"web",
		"deep_browser",
		"media",
	]);
	assert.deepEqual(profilesOf("", "audio"), [
		"editor_core",
		"web",
		"deep_browser",
		"media",
	]);
	assert.deepEqual(profilesOf("", "open"), [
		"editor_core",
		"web",
		"deep_browser",
	]);
	assert.deepEqual(profilesOf("", "extract"), [
		"editor_core",
		"web",
		"deep_browser",
		"extract",
	]);
	assert.deepEqual(profilesOf("", "caption"), ["editor_core", "caption"]);
	assert.deepEqual(profilesOf("", "transcribe"), ["editor_core", "caption"]);
	assert.deepEqual(profilesOf("", "export"), ["editor_core", "export"]);
	assert.deepEqual(profilesOf("", "trim"), ["editor_core"]);
	assert.deepEqual(profilesOf("", "nope-not-a-command"), ["editor_core"]);
});

test("GATE6-INV: composition invariants hold for every profile set", () => {
	for (const id of ALL_IDS) {
		const plan = planCapabilities("", null);
		void plan;
	}
	// Invariants over hand-built combinations (not just observed plans).
	const combos: ToolProfileId[][] = [
		["editor_core"],
		["editor_core", "web"],
		["editor_core", "web", "deep_browser"],
		["editor_core", "media"],
		["editor_core", "web", "deep_browser", "media"],
		["editor_core", "web", "deep_browser", "extract"],
		["editor_core", "caption"],
		["editor_core", "export"],
		ALL_IDS,
	];
	for (const combo of combos) {
		const names = composeToolNames(combo);
		// Deduplicated.
		assert.equal(names.length, new Set(names).size);
	}
	// extract implies deep_browser; deep_browser implies web (planner-level).
	for (const text of [
		"Open this site and find their press kit.",
		"Read this webpage and give me the pricing table.",
	]) {
		const p = profilesOf(text);
		assert.ok(
			p.includes("extract") && p.includes("deep_browser") && p.includes("web"),
		);
	}
});

test("GATE6-BUDGET: profile unions stay within request budgets", () => {
	const registry = buildEditorTools();
	const registryNames = new Set(Object.keys(registry));
	for (const id of ALL_IDS) {
		for (const name of TOOL_PROFILES[id]) {
			assert.ok(
				registryNames.has(name),
				`profile ${id} lists unknown tool ${name}`,
			);
		}
		const built = Object.keys(buildToolsForProfile(id));
		assert.ok(
			built.length <= 70,
			`profile ${id} has ${built.length} tools (cap 70)`,
		);
	}
	const core = Object.keys(buildToolsForProfile("editor_core"));
	assert.ok(core.length >= 15 && core.length <= 70);
});

/**
 * THE headline invariant this architecture change exists for.
 *
 * Before: 162 registry tools, 45 reachable through profiles, 117 stripped by
 * `filterActiveTools` while SYSTEM_PROMPT still advertised them — so the model
 * was told about tools it could never call and stalled in reasoning.
 *
 * After: profiles are generated from the canonical catalog, so the union of
 * every profile MUST equal the registry. A tool that exists is grantable, and
 * a tool that is grantable exists.
 */
test("GATE6-COVERAGE: profile union equals the registry (no stripped tools)", () => {
	const registry = buildEditorTools();
	const registryNames = new Set(Object.keys(registry));
	const union = new Set<string>();
	for (const id of ALL_IDS) {
		for (const name of TOOL_PROFILES[id]) union.add(name);
	}
	const unreachable = [...registryNames].filter((n) => !union.has(n));
	assert.deepEqual(
		unreachable,
		[],
		`registry tools unreachable in every profile: ${unreachable.join(", ")}`,
	);
	const phantom = [...union].filter((n) => !registryNames.has(n));
	assert.deepEqual(
		phantom,
		[],
		`profiles grant tools that do not exist: ${phantom.join(", ")}`,
	);
});

test("GATE6-PROMPT: every tool SYSTEM_PROMPT documents is grantable", () => {
	const registry = buildEditorTools();
	const registryNames = new Set(Object.keys(registry));
	const union = new Set<string>();
	for (const id of ALL_IDS) {
		for (const name of TOOL_PROFILES[id]) union.add(name);
	}
	const words = new Set(SYSTEM_PROMPT.match(/\b[a-z][a-z0-9_]{2,}\b/g) ?? []);
	const advertised = [...words].filter((w) => registryNames.has(w));
	assert.ok(advertised.length > 60, "prompt advertising looks thin");
	const stripped = advertised.filter((n) => !union.has(n));
	assert.deepEqual(
		stripped,
		[],
		`SYSTEM_PROMPT documents tools no profile grants: ${stripped.join(", ")}`,
	);
});

test("GATE6-PLAN: active tools equal the composed profile union", () => {
	const registry = buildEditorTools();
	const names = planActiveTools(
		"Search the web for a documentary about Indian railways and put the trailer on my timeline.",
		null,
	);
	const expected = composeToolNames([
		"editor_core",
		"web",
		"deep_browser",
		"media",
	]).filter((n) => n in registry);
	assert.deepEqual([...names].sort(), [...expected].sort());
	// sendTools-off equivalent: planner output is ignored by the caller when
	// the agent holds no tools — documented here, enforced in the hook.
	assert.deepEqual(
		planActiveTools("Trim the last clip.", null).length > 0,
		true,
	);
});

test("GATE6-TEXT: planning text skips system-delivered vision frames", () => {
	const frame = {
		role: "user",
		content: [
			{
				type: "text",
				text: "[SYSTEM-DELIVERED FRAME f1 @ 120ms — source: capture]\nAnalyze this frame against the earlier inspect_frame question.",
			},
		],
	};
	assert.equal(extractPlanningText([frame]), "");
	assert.equal(
		extractPlanningText([
			{
				role: "user",
				content: [{ type: "text", text: "Find a stock video of Mumbai." }],
			},
			{ role: "assistant", content: [{ type: "text", text: "On it." }] },
			frame,
		]),
		"Find a stock video of Mumbai.",
	);
	assert.equal(
		extractPlanningText([
			{ role: "user", content: "Trim the last clip to 8 seconds." },
		]),
		"Trim the last clip to 8 seconds.",
	);
});

test("GATE7-REQUEST: planRequest restricts the union to attached tools", () => {
	const registry = buildEditorTools() as Record<string, unknown>;
	const request = planRequest(
		"Search the web for a documentary about Indian railways and put the trailer on my timeline.",
		null,
		registry,
	);
	assert.deepEqual(request.profiles, [
		"editor_core",
		"web",
		"deep_browser",
		"media",
	]);
	assert.ok(request.activeTools.length > 0);
	// Budget is measured the way the Rust gateway measures it: serialized
	// schema bytes (GATE 7 body guard is 8 MiB; this is the soft cost guard).
	const schemaBytes = (name: string): number => {
		const tool = registry[name] as {
			description?: unknown;
			parameters?: unknown;
		};
		try {
			return JSON.stringify({
				description: tool?.description,
				parameters: tool?.parameters,
			}).length;
		} catch {
			return 0;
		}
	};
	const bytes = request.activeTools.reduce(
		(n, name) => n + schemaBytes(name),
		0,
	);
	assert.ok(
		bytes < 64 * 1024,
		`worst-case tool payload is ${bytes} bytes (soft cap 64 KiB)`,
	);
	assert.ok(request.activeTools.length <= 130);
	for (const name of request.activeTools) {
		assert.ok(name in registry, `${name} must be attached`);
	}
	// A subset attachment restricts grants to what the agent holds.
	const subset = { trim_clip: registry.trim_clip };
	const narrow = planRequest("Trim the last clip.", null, subset);
	assert.deepEqual(narrow.activeTools, ["trim_clip"]);
});

test("GATE14-E2E: Kolkata media workflow routes to web + browser + media", () => {
	// Runnable half of E2E acceptance 1 (live download/import needs a
	// provider key + staged Chromium + network — packaged CI). Pins that the
	// exact acceptance utterance grants the full retrieval chain.
	assert.deepEqual(
		profilesOf(
			"Find a cinematic aerial video of Kolkata at night, show results, download the selection, import it, place it on the timeline.",
		),
		["editor_core", "web", "deep_browser", "media"],
	);
});

test("GATE15-E2E: pricing-table workflow routes to web + browser + extract", () => {
	// Runnable half of E2E acceptance 2 (live extraction needs Mode A +
	// browser). Pins the structured-extraction utterance to the extract chain.
	assert.deepEqual(
		profilesOf(
			"Open this webpage, read its pricing table, and tell me the three plans and their prices.",
		),
		["editor_core", "web", "deep_browser", "extract"],
	);
});

// ── AUDIT REGRESSIONS (the five reported Agent X failures) ───────────────────

/**
 * Bug 1 — "import the video files to the timeline from the project media
 * panel" used to stall in reasoning forever: SYSTEM_PROMPT told the model
 * `add_to_timeline` / `import_media` exist, `filterActiveTools` stripped both,
 * and no other tool could satisfy the request.
 */
test("AUDIT-1: media-panel import grants add_to_timeline + import_media", () => {
	const text =
		"import the video files to the timeline from the project media panel";
	const plan = planCapabilities(text, null);
	assert.ok(
		!plan.profiles.includes("media"),
		"local media panel ≠ stock search",
	);
	assert.ok(!plan.profiles.includes("deep_browser"), "no browser needed");
	const names = new Set(planActiveTools(text, null));
	assert.ok(names.has("add_to_timeline"), "add_to_timeline must be granted");
	assert.ok(names.has("import_media"), "import_media must be granted");
});

/**
 * Bug 2 — "open the web browser and search for videos" matched NO deep_browser
 * and NO web signal, so the model received zero browser tools and answered
 * conversationally ("hi hello").
 *
 * Slice 6: this phrasing now enters browser-first web-research mode — the
 * persistent visible browser is the ONLY retrieval mechanism, so the ephemeral
 * `web_search` helper is deliberately NOT granted (no external Chrome).
 */
test("AUDIT-2: browser phrasing grants browser (browser-first, no web_search)", () => {
	const text = "open the web browser and search for some videos online";
	const plan = planCapabilities(text, null);
	assert.ok(plan.profiles.includes("deep_browser"), "browser profile");
	assert.ok(!plan.profiles.includes("web"), "no ephemeral web_search profile");
	assert.ok(!plan.profiles.includes("media"), "no Pexels profile");
	const names = new Set(planActiveTools(text, null));
	assert.ok(names.has("browser_open"), "browser_open must be granted");
	assert.ok(names.has("browser_observe"), "browser_observe must be granted");
	assert.ok(!names.has("web_search"), "web_search must NOT be granted");
	assert.ok(!names.has("search_media"), "search_media must NOT be granted");
});

/** Bug 2b — direct web research phrasing. */
test("AUDIT-2b: 'search the web for X' and 'look up X online'", () => {
	for (const text of [
		"search the web for the official site",
		"look up the runtime pricing online",
	]) {
		const names = new Set(planActiveTools(text, null));
		assert.ok(names.has("web_search"), `${text} → web_search`);
	}
});

/**
 * The control-plane mapping table from the architecture spec: every listed
 * request must reach the tools that can actually perform it.
 */
test("AUDIT-MAP: request → reachable capability tools", () => {
	const cases: Array<[string, string[]]> = [
		["Trim the first five seconds.", ["trim_clip"]],
		["Move this clip to track 2.", ["move_clip", "update_track"]],
		["Make it 20% slower.", ["update_clip_properties"]],
		["Add a marker.", ["add_marker"]],
		["Change the opacity.", ["update_clip_properties"]],
		["Add a keyframe.", ["set_keyframe"]],
		["Are my captions overlapping?", ["inspect_frame", "get_clip"]],
		["Transcribe this clip.", ["transcribe_media"]],
		["Export this.", ["export_video"]],
		["Find the official website.", ["web_search"]],
		[
			"Find a cinematic Kolkata night video and add it to the timeline.",
			["search_media", "add_to_timeline"],
		],
	];
	for (const [text, required] of cases) {
		const names = new Set(planActiveTools(text, null));
		for (const tool of required) {
			assert.ok(
				names.has(tool),
				`"${text}" must grant ${tool} (got: ${[...names].slice(0, 8)}…)`,
			);
		}
	}
});
