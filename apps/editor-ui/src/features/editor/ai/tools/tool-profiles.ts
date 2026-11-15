import type { ToolSet } from "ai";
import { buildEditorTools } from "./registry";
import {
	type CapabilityFamily,
	TOOL_CATALOG,
	familyMembers,
} from "./tool-catalog";

/**
 * GATE 6: capability-scoped tool profiles (locked plan §9).
 *
 * PROFILES ARE GENERATED — this file no longer hand-maintains tool lists.
 * `PROFILE_FAMILIES` maps a profile to the capability families it grants, and
 * `tool-catalog.ts` owns the family of every registry tool. That is what makes
 * the audited "162 registry / 45 reachable / 117 stripped" condition
 * structurally impossible: adding a tool to the registry puts it in a family,
 * and every family belongs to a profile.
 *
 * `web` is `["web_search"]`; the tool now exists in the registry, so the
 * interim deep_browser carrier (capability-planner `withCarrier`) retires on
 * its own.
 */

export type ToolProfileId =
	/** Always-on base: inspect, navigate, select, clip ops, tracks, markers, text, effects. */
	| "editor_core"
	/**
	 * The research continuation surface: the coordinator, and nothing else.
	 *
	 * Not intent-derived — see the note on `RESEARCH_ONLY_TOOLS` below. Added
	 * because a research task must be able to *continue* without being handed the
	 * whole editor, and the planner had no vocabulary for "continue".
	 */
	| "research_only"
	| "web"
	| "deep_browser"
	| "media"
	| "extract"
	| "caption"
	| "export"
	| "keyframe"
	| "color"
	| "mask"
	| "audio"
	| "media_library"
	| "vision"
	| "sequence"
	| "render"
	| "help";

/**
 * Profile → capability families. The ONLY place a profile's membership is
 * decided.
 *
 * Browser-flagged tools are dropped from every profile except
 * `deep_browser`/`extract`, so a plain edit request never receives a browser
 * tool it cannot meaningfully call.
 */
export const PROFILE_FAMILIES: Record<ToolProfileId, CapabilityFamily[]> = {
	/**
	 * Membership is spelled out in `RESEARCH_ONLY_TOOLS` rather than derived from
	 * families, so this entry is intentionally empty of families: a family-based
	 * derivation cannot express "these eleven calls, and nothing else". The list
	 * below is filtered against the catalog, so the two cannot drift silently.
	 */
	research_only: [],
	editor_core: [
		"project_read",
		"transport",
		"view",
		"selection",
		"clip_edit",
		"timeline_edit",
		"effect",
		"transition",
		"marker",
		"track_edit",
		"text",
	],
	web: ["web_search"],
	deep_browser: ["browser"],
	media: ["media_search"],
	extract: ["extraction"],
	caption: ["captions", "transcription"],
	export: ["export"],
	keyframe: ["keyframe"],
	color: ["color"],
	mask: ["mask"],
	audio: ["audio"],
	media_library: ["media_library"],
	vision: ["visual_inspection", "project_validate"],
	sequence: ["sequence"],
	render: ["render"],
	help: ["skills", "help", "agent_meta"],
};

/** Profiles allowed to hold browser-backed tools. */
const BROWSER_PROFILES: ReadonlySet<ToolProfileId> = new Set([
	"deep_browser",
	"extract",
]);

function membersOf(id: ToolProfileId): string[] {
	const wanted = new Set<string>();
	for (const family of PROFILE_FAMILIES[id]) {
		for (const name of familyMembers(family)) wanted.add(name);
	}
	const allowBrowser = BROWSER_PROFILES.has(id);
	const out: string[] = [];
	for (const name of wanted) {
		if (!allowBrowser && TOOL_CATALOG[name]?.browserRelated) continue;
		out.push(name);
	}
	return out;
}

/**
 * The research continuation surface: the coordinator, and nothing else.
 *
 * WHY THIS EXISTS AS A PROFILE. Tool exposure was purely intent-derived, so the
 * turn that answered a clarification was planned from the *answer's* text —
 * "free, vertical, duration doesn't matter" — which reads as an editor chore,
 * not a web research task. The planner answered `editor_core`, and the model was
 * sent 67 editor tools to decide that it should continue the browser research
 * task it had already started. It reasoned and emitted nothing
 * (`AI_REASONING_ONLY`).
 *
 * The tool set was never the root cause — losing the task was — but fixing only
 * the task would have restored `editor_core + deep_browser` and made the payload
 * *worse*. So both halves are needed: a durable intent, and a surface sized to
 * what the continuation actually does.
 *
 * Eleven tools, and the list is not arbitrary:
 *
 * - the eight coordinator calls (`research_start/status/expand/discover/
 *   acquire/fulfill`, plus `media_present`), which is the whole deterministic
 *   research loop;
 * - `media_acquire`, the one acquisition entry point, because a research task
 *   that finds candidates will eventually be asked to import them;
 * - `browser_stop`, because a person must be able to abandon the run from the
 *   same surface they are watching it in.
 *
 * What is deliberately absent is as important: `editor_core`. Timeline editing,
 * effects, tracks, transport, captions and keyframes cannot help a search, and
 * each one is a tool schema the model must read before it can answer "what
 * should I do next". Low-level browser primitives (`browser_click`,
 * `browser_type`, `browser_navigate`, …) are also absent, because the coordinator
 * performs the visible click/type/scroll itself — exposing the primitives invites
 * the hand-driven improvisation the browser-first contract forbids. They return
 * when a task genuinely needs manual control.
 */
const RESEARCH_ONLY_TOOLS: readonly string[] = [
	"browser_research_start",
	"browser_research_status",
	"browser_research_expand",
	"browser_research_discover",
	"browser_research_takeover",
	"browser_research_resume",
	"browser_research_acquire",
	"browser_research_fulfill",
	"browser_media_present",
	"browser_media_acquire",
	"browser_stop",
];

export const RESEARCH_ONLY_TOOL_NAMES: readonly string[] =
	RESEARCH_ONLY_TOOLS;

/** Profile → tool names, generated from the canonical catalog.
 * Built once: the catalog is immutable for the process lifetime.
 *
 * `research_only` is the one exception to "generated from the catalog": its
 * membership is a product decision about which coordinator calls constitute a
 * research continuation, and it is therefore spelled out above. Every name in it
 * is still filtered against the catalog by [`membersOf`]'s successor below, so a
 * renamed tool cannot leave a dangling entry behind.
 */
export const TOOL_PROFILES: Record<ToolProfileId, string[]> = Object.freeze(
	Object.fromEntries(
		(Object.keys(PROFILE_FAMILIES) as ToolProfileId[]).map((id) => [
			id,
			Object.freeze(
				id === "research_only"
					? RESEARCH_ONLY_TOOLS.filter((name) => name in TOOL_CATALOG)
					: membersOf(id),
			),
		]),
	) as Record<ToolProfileId, string[]>,
) as Record<ToolProfileId, string[]>;

export const ALL_PROFILE_IDS = Object.keys(TOOL_PROFILES) as ToolProfileId[];

/** Subset of the registry to the named profile. Unknown names are dropped. */
export function buildToolsForProfile(id: ToolProfileId): ToolSet {
	const all = buildEditorTools() as Record<string, unknown>;
	const wanted = new Set(TOOL_PROFILES[id]);
	return Object.fromEntries(
		Object.entries(all).filter(([name]) => wanted.has(name)),
	) as ToolSet;
}
