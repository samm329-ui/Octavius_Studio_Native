import { buildEditorTools } from "./registry";
import { TOOL_PROFILES, type ToolProfileId } from "./tool-profiles";

export {
	ALL_PROFILE_IDS,
	TOOL_PROFILES,
	type ToolProfileId,
} from "./tool-profiles";

/**
 * GATE 6: deterministic capability planner (locked plan §9).
 *
 * A COARSE pre-selector, not a semantic interpreter: it grants tool CLASSES
 * per request. Agent X decides the actual calls (including whether structured
 * extraction is needed) within the grant. It is never LLM-selected and runs inside
 * `prepareStep` BEFORE each model call — the SDK-native ordering of the
 * locked "Planner → Composer → ToolLoopAgent" topology.
 *
 * `slash` is authoritative when present, but slash commands bypass Agent X
 * today (`handleSend` routes them to `runSlash`), so the slash table is the
 * NL/slash CONVERGENCE contract consumed by GATE 11's remap — not a live
 * agent path yet.
 */

export type Capability =
	| "edit"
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

export interface Plan {
	profiles: ToolProfileId[];
	reasons: string[];
}

interface Signal {
	cap: Capability;
	patterns: RegExp[];
	weight: number;
}

const SIGNALS: Signal[] = [
	{
		cap: "web",
		patterns: [
			/\bwebsites?\b/i,
			/\bofficial sites?\b/i,
			/\bsearch the web\b/i,
			/\bdocumentary about\b/i,
			/\bwhat is\b/i,
			/\bwho is\b/i,
			/\bnews\b/i,
		],
		weight: 2,
	},
	{
		cap: "deep_browser",
		patterns: [
			/\bopen (this|the|that) (site|page|url|link)\b/i,
			/\bdownload from\b/i,
			/\bput .* (on|in).*timeline\b/i,
			/\badd .*to.*timeline\b/i,
			/https?:\/\//i,
		],
		weight: 3,
	},
	{
		cap: "extract",
		patterns: [
			/\bextract\b/i,
			/\bpress ?kits?\b/i,
			/\bpricing tables?\b/i,
			/\bspecs?\b/i,
			/\blists?\b/i,
			/\bcollect\b/i,
			/\bcontact details\b/i,
			/\bdownload links\b/i,
			/\bfind\b.*\b(on|in)\b.*\bpages?\b/i,
			/\bget the\b/i,
			/\bshow me the\b/i,
			/\bidentify\b/i,
		],
		weight: 2,
	},
	{
		cap: "caption",
		patterns: [/\bcaptions?\b/i, /\bsubtitles?\b/i, /\btranscribe\b/i],
		weight: 3,
	},
	{
		cap: "export",
		patterns: [/\bexport\b/i, /\brender\b/i, /\bpublish\b/i],
		weight: 3,
	},
	// ── control-plane families (added with the generated profile set) ─────────
	{
		cap: "keyframe",
		patterns: [
			/\bkeyfram/i,
			/\banimat/i,
			/\bover time\b/i,
			/\binterpolat/i,
			/\bspeed ramp/i,
			/\bslow[- ]?mo\b/i,
			/\ban ease\b/i,
		],
		weight: 3,
	},
	{
		cap: "color",
		patterns: [
			/\bcolou?r grad/i,
			/\bgrad(e|ing)\b/i,
			/\blumetri\b/i,
			/\bexposure\b/i,
			/\bsaturation\b/i,
			/\bcontrast\b/i,
			/\bwarm(er|th)?\b/i,
			/\bcool(er)?\b/i,
			/\bvignette\b/i,
			/\b(rg|rgb) curves?\b/i,
			/\bhue\b/i,
			/\bwhite balance\b/i,
			/\bbrightness\b/i,
		],
		weight: 3,
	},
	{
		cap: "mask",
		patterns: [
			/\bmask(ed|s)?\b/i,
			/\bblend mode\b/i,
			/\bcomposit/i,
			/\broto scope\b/i,
			/\brotoscope\b/i,
		],
		weight: 3,
	},
	{
		cap: "audio",
		patterns: [
			/\baudio\b/i,
			/\bvolume\b/i,
			/\blouder\b/i,
			/\bquieter\b/i,
			/\bfade\b/i,
			/\bcompressor\b/i,
			/\b(equali[sz]er|EQ)\b/i,
			/\bnoise (reduction|removal|remove)\b/i,
			/\bduck/i,
			/\bnormalize\b/i,
			/\bloudness\b/i,
			/\breverb\b/i,
			/\bpitch\b/i,
			/\bsilence\b/i,
			/\blevels?\b/i,
		],
		weight: 3,
	},
	{
		cap: "media_library",
		patterns: [
			/\bmedia (panel|library|bin)\b/i,
			/\b(folder|folders|asset|assets)\b/i,
			/\borganiz/i,
			/\b(rename|relabel) (the )?(clip|asset|file)\b/i,
			/\b(import|add) [^.]{0,40} (files?|media) (from|in|to) (the )?(project )?media\b/i,
		],
		weight: 3,
	},
	{
		cap: "vision",
		patterns: [
			/\binspect\b/i,
			/\blook(s|ed)? (at|wrong|okay|ok|good|bad|off)\b/i,
			/\bdoes (it|this|that) look\b/i,
			/\bis (it|this|that) (overlapping|aligned|synced|cut)\b/i,
			/\boverlapping\b/i,
			/\bpreview (frame|still)\b/i,
			/\bwhy does\b/i,
		],
		weight: 3,
	},
	{
		cap: "sequence",
		patterns: [
			/\b(frame rate|fps|resolution|canvas|background colou?r)\b/i,
			/\b(sequence|timeline) (settings|properties)\b/i,
		],
		weight: 3,
	},
	{
		cap: "render",
		patterns: [
			/\bpre[- ]?render\b/i,
			/\b(render )?cache\b/i,
			/\bprox(y|ies)\b/i,
		],
		weight: 3,
	},
	{
		cap: "help",
		patterns: [
			/\b(what|how) (do|does|is|are|can)\b/i,
			/\bexplain\b/i,
			/\bteach\b/i,
			/\bwhere (is|are|do)\b/i,
			/\bwhat can you do\b/i,
		],
		weight: 2,
	},
	// G4: natural browser phrasing the old table could not recognize
	// ("open the web browser and search for videos" matched nothing).
	{
		cap: "deep_browser",
		patterns: [
			/\b(open|launch|start|show) (the |a |this )?(web ?)?browser\b/i,
			/\bbrowser\b/i,
			/\bnavigate to\b/i,
			/\bon (the |this )?page\b/i,
			/\bscroll (down|up|the page)\b/i,
		],
		weight: 3,
	},
	// G4: natural search phrasing ("search the web for X" existed; the
	// conversational forms did not).
	{
		cap: "web",
		patterns: [
			/\bsearch (the |on )?(web|internet|online)\b/i,
			/\bsearch (for )?[^.]{0,60} (on|from|via|through) the (web|internet|online)\b/i,
			/\blook up\b/i,
			/\bonline\b/i,
			/\bgoogle\b/i,
			/\bresearch\b/i,
			/\bfind (me )?(something|anything|videos?|images?|photos?) (on|from) the\b/i,
		],
		weight: 2,
	},
];

const ACTIVATION_THRESHOLD = 2;

/**
 * Media scoring with a noun/modifier split. Bare nouns (`clip`, `video`,
 * `audio`, …) overwhelmingly refer to TIMELINE objects ("trim the clip",
 * "fix the audio") and must NOT trigger media search alone. They count only
 * with retrieval context (a search verb). Modifiers (`stock`, `footage`,
 * `trailer`, `4k`, …) unambiguously mean external footage and fire alone.
 */
const MEDIA_MODIFIERS: RegExp[] = [
	/\bstock\b/i,
	/\bb-?roll\b/i,
	/\bfootage\b/i,
	/\btrailers?\b/i,
	/\bteasers?\b/i,
	/\bcommercials?\b/i,
	/\b4k\b/i,
	/\bdrone shots?\b/i,
	/\baerial\b/i,
];

const MEDIA_NOUNS: RegExp[] = [
	/\bclips?\b/i,
	/\bvideos?\b/i,
	/\bmovies?\b/i,
	/\bfilms?\b/i,
	/\bscenes?\b/i,
	/\bvisuals?\b/i,
	/\baudio\b/i,
	/\bmusic\b/i,
];

const RETRIEVAL_VERBS =
	/\b(find|search|get|need|want|import|download|show|bring|locate|fetch)\b/i;

function mediaScore(text: string): number {
	let score = 0;
	for (const pattern of MEDIA_MODIFIERS) {
		if (pattern.test(text)) score += 3;
	}
	if (RETRIEVAL_VERBS.test(text)) {
		for (const pattern of MEDIA_NOUNS) {
			if (pattern.test(text)) score += 3;
		}
	}
	return score;
}

/**
 * Does an external-media request need the VISIBLE browser, or is the fast
 * structured stock provider enough?
 *
 * The locked plan (06.1) forbids routing on the literal word "browser": the
 * canonical request "Find me some scenic city sunset skyline footage" contains
 * no such word yet the agent must be able to research it in the browser the
 * user can see. This predicate only decides whether the browser path is
 * AVAILABLE; the LLM still chooses between the two paths inside the grant.
 *
 * Browser-worthy: an explicit site/platform, "online"/"on the web", a request
 * to download or place the result, or a visibly-inspectable gallery.
 */
const NAMED_SITES =
	/\b(youtube|vimeo|pexels|pixabay|unsplash|instagram|tiktok|reddit|twitter|x\.com|facebook|linkedin|github|dailymotion|imgur|stock footage site|archive\.org)\b/i;
const EXTERNAL_MARKERS =
	/\b(online|on the web|from the web|on the internet|somewhere online|off the web|download (it|this|them)|from (a )?site)\b/i;
const INSPECT_MARKERS =
	/\b(look (at|through|for)|browse|scroll through|see (the )?results|what'?s available|show me what)\b/i;

/**
 * A named site only implies browser research when the user is RETRIEVING from
 * it. "Export this for YouTube" names a destination, not a source, so the
 * site name alone must not open a browser.
 */
const RETRIEVAL_OR_BROWSER_VERBS =
	/\b(find|search|look|browse|open|go to|visit|navigate|see|show|check|download|get|fetch|grab)\b/i;

function browserWorthyResearch(text: string): boolean {
	if (NAMED_SITES.test(text) && RETRIEVAL_OR_BROWSER_VERBS.test(text)) return true;
	if (EXTERNAL_MARKERS.test(text)) return true;
	if (INSPECT_MARKERS.test(text)) return true;
	// Placing a RETRIEVED asset on the timeline implies the visible download
	// chain. Guarded by a retrieval/placement verb so a pure local edit
	// ("Render the timeline") never opens a browser.
	if (
		RETRIEVAL_OR_BROWSER_VERBS.test(text) &&
		/\b(timeline|import (it|this|them)|add it to|put it)\b/i.test(text)
	)
		return true;
	return false;
}

/**
 * An explicit structured-provider cue: the user named a stock library, so the
 * fast path is unambiguously the right one and no browser window is needed.
 */
const STRUCTURED_MEDIA_CUES =
	/\b(stock|pexels|pixabay|shutterstock|getty images?|adobe stock|artgrid|envato)\b/i;

/**
 * Should the browser path be added to an external-media request?
 *
 * Locked plan 06.1: a bare "find me a video of …" is the AGENT's decision —
 * it may pick the fast structured provider OR visible browser research
 * depending on specificity and whether results need visual inspection. For
 * that choice to exist at all, BOTH paths must be inside the grant. Only an
 * explicit stock-library cue narrows it to the structured path, because there
 * the user has already named where the footage should come from.
 */
function grantBrowserForMedia(text: string): boolean {
	return !STRUCTURED_MEDIA_CUES.test(text);
}

/**
 * Browser-first web research (Slice 6).
 *
 * When the user explicitly asks to open the web/browser and search, the run
 * must use ONLY the persistent visible browser. No Pexels API, no legacy
 * `web_search` (DDG/Bing ephemeral tab), no ephemeral `browser-search` helper.
 * This is an internal tool-projection decision, not a UI toggle.
 *
 * Explicit stock-library cues win ("Search Pexels for ...") — there the user
 * named where the footage should come from, so the structured path applies.
 */
const OPEN_BROWSER_MARKERS =
	/\b(open|launch|start|show)\b[^.]{0,60}\b(browser|web)\b/i;

const RESEARCH_MARKERS =
	/\b(search|find|look|browse|research|footage|videos?|clips?|skyline)\b/i;

export function isBrowserFirstResearchRequest(text: string): boolean {
	if (STRUCTURED_MEDIA_CUES.test(text)) return false;
	if (!OPEN_BROWSER_MARKERS.test(text)) return false;
	return RESEARCH_MARKERS.test(text);
}

/**
 * An explicit stock PROVIDER name. Unlike the bare word "stock" (which also
 * describes what the user wants to find), a provider name says WHERE the
 * footage must come from — and that wins over every browser doorway.
 */
const NAMED_MEDIA_PROVIDERS =
	/\b(pexels|pixabay|shutterstock|getty images?|adobe stock|artgrid|envato)\b/i;

/**
 * Explicit web/browser retrieval intent: the user said the answer lives on
 * the web, not in a named library.
 */
const WEB_RETRIEVAL_INTENT =
	/\b(search the web|search on the web|search the internet|on the web|from the web|off the web|go on the web|open the browser|in the browser|on the internet|from the internet|online)\b/i;

/**
 * Media/content discovery: the user is looking for footage or images to USE,
 * not asking about a timeline object.
 */
const MEDIA_DISCOVERY =
	/\b(footage|videos?|clips?|skyline|stock|b-?roll|trailers?|teasers?|commercials?|drone shots?|aerial|movies?|films?|scenes?|visuals?|photos?|images?|4k)\b/i;

/**
 * Explicit timeline/download placement: the user named where the asset must
 * END UP, not just where to look. That shape keeps the locked composition
 * grant (web + deep_browser + media — the agent chooses the retrieval path
 * and owns the download+import chain), so it is carved out of the
 * deterministic mode below.
 */
const PLACEMENT_INTENT =
	/\b(put .* on .*timeline|add .*to.*timeline|download (it|this|them|the)|import (it|this|them))\b/i;

/**
 * WEB_MEDIA_RESEARCH: the deterministic research mode.
 *
 * Explicit web intent + media discovery enters the SAME visible-browser-only
 * mode as `isBrowserFirstResearchRequest`, no matter how the sentence is
 * phrased ("search the web for skyline footage", "find clips online", "go on
 * the web and find…"). Only a NAMED provider ("Search Pexels for…") escapes
 * it — the bare word "stock" does not, because paired with an explicit web
 * intent it describes WHAT to find, not WHERE.
 *
 * Two shapes stay out, deliberately:
 * - a bare media ask with no web intent ("Find me skyline footage") stays the
 *   agent's choice between the structured provider and the browser, per the
 *   locked 06.1 rule;
 * - an explicit placement ("put the trailer on my timeline") keeps the locked
 *   composition grant, because the download+import chain is named in the ask.
 */
export function isWebMediaResearchRequest(text: string): boolean {
	if (NAMED_MEDIA_PROVIDERS.test(text)) return false;
	if (PLACEMENT_INTENT.test(text)) return false;
	if (!WEB_RETRIEVAL_INTENT.test(text)) return false;
	return MEDIA_DISCOVERY.test(text);
}

/** Locked slash → profile mapping (target state; consumed by GATE 11). */
function slashPlan(slash: string): Plan {
	const name = slash.replace(/^\//, "").toLowerCase();
	const base: ToolProfileId[] = ["editor_core"];
	const reasons = [`slash:/${name}`];
	switch (name) {
		case "search":
		case "find":
			return { profiles: [...base, "web"], reasons };
		case "footage":
		case "image":
		case "audio":
			return {
				profiles: [...base, "web", "deep_browser", "media"],
				reasons,
			};
		case "open":
			return { profiles: [...base, "web", "deep_browser"], reasons };
		case "extract":
			return {
				profiles: [...base, "web", "deep_browser", "extract"],
				reasons,
			};
		case "caption":
		case "transcribe":
			return { profiles: [...base, "caption"], reasons };
		case "export":
			return { profiles: [...base, "export"], reasons };
		default:
			return { profiles: base, reasons };
	}
}

/**
 * Capabilities whose activation grants exactly one generated profile.
 * `caption`/`export` and every control-plane family added with the canonical
 * catalog resolve through this table; `web`/`deep_browser`/`media`/`extract`
 * carry transitive implications and stay hand-written above.
 */
const DIRECT_PROFILE_SIGNALS: ReadonlyArray<{
	cap: Capability;
	profile: ToolProfileId;
	reason: string;
}> = [
	{ cap: "caption", profile: "caption", reason: "caption/transcribe intent" },
	{ cap: "export", profile: "export", reason: "export/render intent" },
	{ cap: "keyframe", profile: "keyframe", reason: "animation/keyframe intent" },
	{ cap: "color", profile: "color", reason: "color-grade intent" },
	{ cap: "mask", profile: "mask", reason: "mask/compositing intent" },
	{ cap: "audio", profile: "audio", reason: "audio-mix intent" },
	{
		cap: "media_library",
		profile: "media_library",
		reason: "media-panel/asset intent",
	},
	{ cap: "vision", profile: "vision", reason: "inspection/validation intent" },
	{ cap: "sequence", profile: "sequence", reason: "sequence-settings intent" },
	{ cap: "render", profile: "render", reason: "pre-render/cache intent" },
	{ cap: "help", profile: "help", reason: "explanation/how-to intent" },
];

export function planCapabilities(text: string, slash: string | null): Plan {
	if (slash) return finalize(slashPlan(slash));
	// Slice 6: explicit "open the browser/web and search" enters browser-first
	// web-research mode. Only the persistent visible browser may retrieve.
	// No `web_search` (ephemeral DDG/Bing tab), no `media` (Pexels API), no
	// legacy browser-search helper. Deep-browser tools only.
	if (isBrowserFirstResearchRequest(text)) {
		return {
			profiles: ["editor_core", "deep_browser"],
			reasons: [
				"editor_core: always",
				"deep_browser: browser-first web research (explicit open-browser + search; Pexels/web_search suppressed)",
			],
		};
	}
	// WEB_MEDIA_RESEARCH: explicit web intent + media discovery enters the SAME
	// mode regardless of phrasing. The bypass returns directly (no `finalize`):
	// the `web` profile carries `web_search`, and granting it would hand the
	// model the exact ephemeral shortcut this mode exists to remove.
	if (isWebMediaResearchRequest(text)) {
		return {
			profiles: ["editor_core", "deep_browser"],
			reasons: [
				"editor_core: always",
				"deep_browser: WEB_MEDIA_RESEARCH (explicit web intent + media discovery; Pexels/web_search suppressed)",
			],
		};
	}
	const score: Record<string, number> = {};
	for (const signal of SIGNALS) {
		for (const pattern of signal.patterns) {
			if (pattern.test(text)) {
				score[signal.cap] = (score[signal.cap] ?? 0) + signal.weight;
			}
		}
	}
	score.media = mediaScore(text);
	const on = (cap: Capability) => (score[cap] ?? 0) >= ACTIVATION_THRESHOLD;
	const set = new Set<ToolProfileId>(["editor_core"]);
	const reasons = ["editor_core: always"];
	// Pointing at the PROJECT media panel/library is a local-asset intent, not
	// a stock-search intent — never route it to the Pexels search profile or
	// to the browser download chain.
	const localMediaLibrary = /\b(project )?media (panel|library|bin)\b/i.test(
		text,
	);
	if (
		on("deep_browser") ||
		browserWorthyResearch(text) ||
		(on("media") && !localMediaLibrary && grantBrowserForMedia(text))
	) {
		set.add("deep_browser");
		reasons.push("deep_browser: external research / place intent");
	}
	// Pointing at the PROJECT media panel/library is a local-asset intent, not
	// a stock-search intent — never route it to the Pexels search profile.
	if (on("media") && !localMediaLibrary) {
		set.add("media");
		reasons.push("media: footage/trailer/video intent");
	}
	if (on("extract")) {
		set.add("deep_browser");
		set.add("extract");
		reasons.push("extract: structured-from-page intent");
	}
	// Signals that map 1:1 onto a generated profile. Each grant is recorded
	// with the capability that produced it so the plan stays inspectable.
	for (const { cap, profile, reason } of DIRECT_PROFILE_SIGNALS) {
		if (!on(cap)) continue;
		if (set.has(profile)) continue;
		set.add(profile);
		reasons.push(`${profile}: ${reason}`);
	}
	// deep_browser implies web (signal OR grant — extract grants
	// deep_browser without a browser signal, and web must follow).
	if (on("web") || set.has("deep_browser")) {
		set.add("web");
		reasons.push("web: info/site intent");
	}
	return finalize({ profiles: [...set], reasons });
}

/** Canonical profile order + transitive implications + interim carrier. */
const PROFILE_ORDER: ToolProfileId[] = [
	"editor_core",
	// Ahead of the retrieval profiles on purpose: a research continuation must
	// be ordered as "the research tool set, plus whatever else this task needs",
	// so the coordinator stays first in any composition that includes it.
	"research_only",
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

function finalize(plan: Plan): Plan {
	const set = new Set(plan.profiles);
	const reasons = [...plan.reasons];
	// extract implies deep_browser implies web (transitive closure).
	if (set.has("extract") && !set.has("deep_browser")) {
		set.add("deep_browser");
		reasons.push("deep_browser: implied by extract");
	}
	if (set.has("deep_browser") && !set.has("web")) {
		set.add("web");
		reasons.push("web: implied by deep_browser");
	}
	const ordered = PROFILE_ORDER.filter((id) => set.has(id));
	return withCarrier({ profiles: ordered, reasons });
}

/**
 * Safety net for the retired GATE-8 carrier.
 *
 * Historically `web_search` did not exist, so a `web` plan with an empty web
 * profile granted `deep_browser` (the agent drove a search engine by hand).
 * The tool now exists in the registry, so `webResolves` is true and this
 * function is a no-op — pure-web plans stay pure-web (pinned by
 * `tests/web-search-contract.test.ts`). It is kept as a guard so a future
 * registry change cannot silently strand a web-only plan with no search tool.
 */
function withCarrier(plan: Plan): Plan {
	if (!plan.profiles.includes("web")) return plan;
	const registry = buildEditorTools() as Record<string, unknown>;
	const webResolves = TOOL_PROFILES.web.some((name) => name in registry);
	if (webResolves) return plan;
	if (plan.profiles.includes("deep_browser")) return plan;
	return {
		profiles: PROFILE_ORDER.filter(
			(id) => plan.profiles.includes(id) || id === "deep_browser",
		),
		reasons: [
			...plan.reasons,
			"deep_browser: interim web carrier (TODO GATE 8: web_search missing)",
		],
	};
}

/** Ordered, deduplicated union of profile tool names. */
export function composeToolNames(profiles: ToolProfileId[]): string[] {
	const seen = new Set<string>();
	const out: string[] = [];
	for (const id of profiles) {
		for (const name of TOOL_PROFILES[id] ?? []) {
			if (!seen.has(name)) {
				seen.add(name);
				out.push(name);
			}
		}
	}
	return out;
}

/**
 * Names the model may call for this request: the composed union, restricted
 * to tools that actually exist (profiles may name future tools).
 */
export function planActiveTools(text: string, slash: string | null): string[] {
	const registry = buildEditorTools() as Record<string, unknown>;
	const plan = planCapabilities(text, slash);
	return composeToolNames(plan.profiles).filter((name) => name in registry);
}

/**
 * One tested seam for the agent harness: plan from text, then restrict the
 * union to the ATTACHED tool set (the envelope-wrapped registry the agent
 * was constructed with). Returns profiles (for telemetry) + names (for
 * `activeTools`). `opts.toolCalling === false` short-circuits to zero tools:
 * the planner knows (via the session tool-support cache) that this model
 * cannot call functions, so no payload is built. Callers add the fallback
 * notice via `noToolsNotice`.
 */
export function planRequest(
	text: string,
	slash: string | null,
	attached: Record<string, unknown>,
	opts?: { toolCalling?: boolean | null },
): Plan & { activeTools: string[] } {
	if (opts?.toolCalling === false) {
		return {
			profiles: [],
			reasons: ["model lacks tool support — chat-only"],
			activeTools: [],
		};
	}
	const plan = planCapabilities(text, slash);
	const activeTools = composeToolNames(plan.profiles).filter(
		(name) => name in attached,
	);
	return { ...plan, activeTools };
}

/**
 * Deterministic trivial-intent classifier (P2 greeting fast-path).
 *
 * Decides BEFORE the ToolLoopAgent runs whether the message is pure chatter
 * that needs zero tools. Deliberately narrow — anything ambiguous falls
 * through to the normal planner. The MODEL never decides this (that would
 * defeat the fast path); a small explicit pattern set + structural guards do.
 * All must hold: short single segment, conversational shape, no URL, no
 * slash/file reference, no action verb, no retrieval question.
 */
const TRIVIAL_PATTERNS: RegExp[] = [
	/^(hi|hey|hello|yo|sup|howdy|hiya|ciao|aloha|namaste)$/i,
	/^(thanks?|thank you|thx|ty|much appreciated|appreciated)$/i,
	/^(ok|okay|k|got it|noted|cool|great|nice|awesome|perfect|sure|yes|yeah|yep|no|nope)$/i,
	/^(bye|goodbye|see you|good (morning|afternoon|evening|night))$/i,
	/^(how are you|what'?s up|how'?s it going)$/i,
];

export function isTrivialIntent(text: string): boolean {
	const raw = text.trim();
	if (!raw || raw.length > 24 || raw.includes("\n")) return false;
	if (/https?:\/\//i.test(raw) || raw.includes("/")) return false;
	const t = raw
		.toLowerCase()
		.replace(/[!?.,…]+$/, "")
		.trim();
	if (!t) return false;
	// Anchored full-match only: "ok, delete everything" must NOT match via
	// its first word. Anything ambiguous falls through to the normal planner.
	// (Action verbs and retrieval questions can never match these patterns,
	// so no separate guards are needed — and greeting patterns containing
	// question words like "how are you" still match.)
	return TRIVIAL_PATTERNS.some((p) => p.test(t));
}

/**
 * Editor-action verbs. The signal tables cover web/extract/caption/export/
 * media/deep_browser; PLAIN TIMELINE EDITS are the always-on `editor_core`
 * baseline and score nothing — so actionability (and the trivial-intent
 * guard above) needs its own detector.
 */
const EDIT_ACTION_VERBS =
	/\b(trim|split|cut|delete|remove|move|duplicate|copy|add|insert|append|apply|undo|redo|play|pause|rename|resize|crop|rotate|mute|import|download|create|make|generate|fix|adjust)\b/i;

/**
 * True when the request needs tool execution to be honored: either a
 * non-core capability fired, or the text names a timeline mutation.
 * Pure chatter ("hi", "thanks") returns false. Note "what is X" fires the
 * web signal, so it counts as actionable (a web lookup IS a tool action).
 */
export function isActionableRequest(
	text: string,
	profiles: ToolProfileId[],
): boolean {
	if (profiles.some((p) => p !== "editor_core")) return true;
	return EDIT_ACTION_VERBS.test(text);
}

/**
 * Transparent fallback notice injected into instructions when the session
 * model cannot call tools. Informational asks get a one-line notice;
 * actionable asks additionally forbid fake completion — the model must say
 * it cannot execute, never "Done".
 */
export function noToolsNotice(actionable: boolean, model: string): string {
	const name = model.trim() || "this model";
	if (actionable) {
		return `TOOL-LESS MODE: ${name} cannot call functions, so NO editor, browser, or media actions are possible in this run. Answer informational parts normally, but for anything requiring an action you MUST say explicitly that you cannot perform it with the current model and suggest switching to a tool-capable model. NEVER claim an action was performed, completed, downloaded, imported, deleted, or exported — nothing was executed.`;
	}
	return `TOOL-LESS MODE: ${name} cannot call functions. Answer directly from knowledge with no tool calls.`;
}

const VISION_FRAME_MARKER = "[SYSTEM-DELIVERED FRAME";

interface PlanningMessage {
	role?: unknown;
	content?: unknown;
}

function messageText(content: unknown): string {
	if (typeof content === "string") return content;
	if (!Array.isArray(content)) return "";
	const parts: string[] = [];
	for (const part of content) {
		if (
			part &&
			typeof part === "object" &&
			"text" in part &&
			typeof (part as { text: unknown }).text === "string"
		) {
			parts.push((part as { text: string }).text);
		}
	}
	return parts.join("\n");
}

/**
 * Latest plannable user text: scans from the end for the newest user message
 * with real text, SKIPPING system-delivered vision frames (they arrive as
 * user messages and must not collapse a web/media plan to editor_core
 * mid-task). Returns "" when nothing plannable exists.
 */
export function extractPlanningText(messages: unknown): string {
	if (!Array.isArray(messages)) return "";
	for (let i = messages.length - 1; i >= 0; i--) {
		const message = messages[i] as PlanningMessage;
		if (!message || message.role !== "user") continue;
		const text = messageText(message.content).trim();
		if (!text) continue;
		if (text.startsWith(VISION_FRAME_MARKER)) continue;
		return text;
	}
	return "";
}
