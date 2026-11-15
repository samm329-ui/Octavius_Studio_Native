/**
 * CANONICAL TOOL CATALOG — the single source of truth for what every Agent X
 * tool *is*.
 *
 * `capability-map.ts` already inventories all 162 registry tools (coverage,
 * approval, destructive, NL, status) but says nothing about which *capability
 * family* a tool belongs to — which is what a request planner needs. This
 * module derives that family, plus the broker-facing flags, from the map in
 * ONE place.
 *
 * Derived consumers (all read from here):
 *   - tool-profiles.ts      -> TOOL_PROFILES (family → tool names)
 *   - capability-planner.ts -> profile composition / activeTools
 *   - broker (prepareStep)  -> requiresToolCalling / requiresVision gates
 *
 * INVARIANT (enforced by tests/tool-catalog.test.ts):
 *   every tool returned by buildEditorTools() has a catalog entry whose
 *   families are non-empty — unless it is listed in CATALOG_EXCLUDED.
 *   A tool that the LLM can see in SYSTEM_PROMPT must be grantable, and a
 *   tool that is grantable must be described by the catalog.
 */

import {
	CAPABILITIES,
	CAPABILITY_BY_ID,
	type Capability,
	type CapabilityStatus,
} from "../capability-map";

/** Capability families — the taxonomy the control plane reasons in. */
export type CapabilityFamily =
	// PROJECT
	| "project_read"
	| "project_validate"
	| "visual_inspection"
	// EDITOR
	| "clip_edit"
	| "timeline_edit"
	| "track_edit"
	| "transform"
	| "keyframe"
	| "color"
	| "mask"
	| "text"
	| "audio"
	| "effect"
	| "transition"
	| "marker"
	| "selection"
	| "transport"
	| "view"
	// RETRIEVAL
	| "web_search"
	| "media_search"
	| "browser"
	| "extraction"
	// AI MEDIA
	| "transcription"
	| "captions"
	// OUTPUT
	| "render"
	| "export"
	// LIBRARY / META
	| "media_library"
	| "sequence"
	| "skills"
	| "help"
	| "agent_meta";

export const ALL_FAMILIES: readonly CapabilityFamily[] = [
	"project_read",
	"project_validate",
	"visual_inspection",
	"clip_edit",
	"timeline_edit",
	"track_edit",
	"transform",
	"keyframe",
	"color",
	"mask",
	"text",
	"audio",
	"effect",
	"transition",
	"marker",
	"selection",
	"transport",
	"view",
	"web_search",
	"media_search",
	"browser",
	"extraction",
	"transcription",
	"captions",
	"render",
	"export",
	"media_library",
	"sequence",
	"skills",
	"help",
	"agent_meta",
];

export interface ToolCatalogEntry {
	/** Registry key. */
	name: string;
	/** Capability families this tool belongs to (never empty unless excluded). */
	families: CapabilityFamily[];
	/** Pure read — never mutates editor, browser, or media library. */
	readOnly: boolean;
	/** Mutates the editor timeline/sequence (opens an undo batch). */
	mutatesEditor: boolean;
	/** Mutates the visible browser session. */
	mutatesBrowser: boolean;
	/** Requires an explicit approval card before executing. */
	approval: boolean;
	browserRelated: boolean;
	mediaRelated: boolean;
	/** Cannot usefully run on a non-vision model. */
	requiresVision: boolean;
	/** Meaningless without provider function-calling support. */
	requiresToolCalling: boolean;
	/** Honors an AbortSignal / can be terminated by a native cancel. */
	abortable: boolean;
	/** Resolvable from natural language (mirrors capability-map `nl`). */
	nl: boolean;
	status: CapabilityStatus;
}

/**
 * Registry tools deliberately absent from the catalog, with the reason.
 * Only `ui-only` capabilities belong here (they have no tool at all).
 */
export const CATALOG_EXCLUDED: Readonly<Record<string, string>> = {
	save_project: "ui-only: autosaves; excluded to avoid surprising writes",
	new_project: "ui-only: destructive, no confirmation flow",
	open_project: "ui-only: disabled in the UI menu",
};

// ── family derivation rules ──────────────────────────────────────────────────

const AUDIO_EFFECT_TOOLS =
	/^(get_audio_effect_catalog|apply_audio_effect|update_audio_effect|remove_audio_effect|list_audio_effects|set_audio_fades|duck_audio_under_clips|reset_audio_ducking)$/;

const MASK_TOOLS =
	/^(add_mask|update_mask|remove_mask|list_masks|set_blend_mode|get_blend_mode)$/;

const COLOR_TOOLS =
	/^(apply_color_grading|update_color_grading|reset_color_grading|reset_color_grading_module|toggle_color_grading|remove_color_grading|get_color_grading|set_rgb_curve|set_hue_sat_curve|set_hsl_secondary|set_vignette|set_global_grading|get_global_grading)$/;

const KEYFRAME_TOOLS =
	/^(set_keyframe|update_keyframe|remove_keyframe|get_keyframes|copy_keyframes|paste_keyframes|clear_clip_keyframes|list_keyframable_properties|set_speed_ramp)$/;

const SELECTION_TOOLS = /^(select_clip|select_all|select_track)$/;

const VIEW_TOOLS = /^(set_zoom|set_scroll|loop|step_frame|set_playhead)$/;

const TRANSPORT_TOOLS = /^(play|pause|stop|undo|redo)$/;

const VISUAL_TOOLS = /^(inspect_frame|get_vision_status)$/;

const PROJECT_READ_TOOLS =
	/^(get_project_summary|get_media_assets|search_clips|get_clip|get_track|get_available_effects|list_markers|list_transitions|get_agent_usage|get_context|list_skills)$/;

const WEB_SEARCH_TOOLS = /^web_search$/;

const EXTRACT_TOOLS = /^research_extract$/;

const MEDIA_SEARCH_TOOLS =
	/^(search_media|preview_media|get_media_details|download_and_import)$/;

const MEDIA_LIBRARY_TOOLS =
	/^(import_media|remove_media|create_folder|rename_folder|move_media_to_folder|delete_folder|rename_asset|browser_import)$/;

const TIMELINE_TOOLS = /^(add_to_timeline|browser_add_to_timeline)$/;

const EXPORT_TOOLS =
	/^(export_video|export_connector_package|set_export_quality)$/;

const AGENT_META_TOOLS = /^(undo_agent_task|redo_agent_task)$/;

const SKILL_TOOLS = /^(create_skill|activate_skill)$/;
const HELP_TOOLS = /^(explain_editor)$/;

function familiesFor(cap: Capability): CapabilityFamily[] {
	const id = cap.id;
	if (cap.status === "ui-only") return [];

	if (VISUAL_TOOLS.test(id)) return ["visual_inspection"];
	if (TRANSPORT_TOOLS.test(id)) return ["transport"];
	if (VIEW_TOOLS.test(id)) return ["view"];
	if (SELECTION_TOOLS.test(id)) return ["selection"];
	if (PROJECT_READ_TOOLS.test(id)) return ["project_read"];
	if (WEB_SEARCH_TOOLS.test(id)) return ["web_search"];
	if (EXTRACT_TOOLS.test(id)) return ["extraction", "browser"];
	if (MEDIA_SEARCH_TOOLS.test(id)) return ["media_search"];
	if (MEDIA_LIBRARY_TOOLS.test(id)) return ["media_library"];
	if (TIMELINE_TOOLS.test(id)) return ["timeline_edit"];
	if (EXPORT_TOOLS.test(id)) return ["export"];
	if (AGENT_META_TOOLS.test(id)) return ["agent_meta"];
	if (SKILL_TOOLS.test(id)) return ["skills"];
	if (HELP_TOOLS.test(id)) return ["help"];

	switch (cap.category) {
		case "transport":
			return ["transport"];
		case "view":
			return ["view"];
		case "selection":
			return ["selection"];
		case "marker":
			return ["marker"];
		case "keyframe":
			return ["keyframe"];
		case "grading":
			return ["color"];
		case "track":
			return ["track_edit"];
		case "caption":
			return id === "transcribe_media"
				? ["transcription", "captions"]
				: ["captions"];
		case "text":
			return ["text"];
		case "transition":
			return ["transition"];
		case "sequence":
			return ["sequence"];
		case "render":
			return ["render"];
		case "media":
			return ["media_library"];
		case "help":
			return ["help"];
		case "read":
			return ["project_read"];
		case "project":
			return EXPORT_TOOLS.test(id) ? ["export"] : ["agent_meta"];
		case "effect": {
			if (AUDIO_EFFECT_TOOLS.test(id)) return ["audio"];
			if (MASK_TOOLS.test(id)) return ["mask"];
			return ["effect"];
		}
		case "clip": {
			if (id === "add_to_timeline") return ["timeline_edit"];
			if (id === "transcribe_media") return ["transcription", "captions"];
			if (id === "analyze_silence" || id === "remove_silence") {
				return ["audio", "project_validate"];
			}
			if (id === "update_clip_properties") return ["transform", "clip_edit"];
			if (KEYFRAME_TOOLS.test(id)) return ["keyframe"];
			if (id === "copy_clip_attributes" || id === "paste_clip_attributes") {
				return ["effect", "clip_edit"];
			}
			return ["clip_edit"];
		}
		case "research": {
			if (id.startsWith("browser_")) {
				if (id === "browser_import") return ["browser", "media_library"];
				if (id === "browser_add_to_timeline")
					return ["browser", "timeline_edit"];
				// `browser_perceive` is read-only and is the source of every ref,
				// so it belongs to the same family as `browser_observe` rather
				// than with the actions. A profile that could click but not
				// perceive could not produce a ref to click.
				if (
					id === "browser_observe" ||
					id === "browser_wait" ||
					id === "browser_perceive" ||
					// Reads the runtime's own ledger; it opens nothing, so it
					// belongs with the observers rather than the actions.
					id === "browser_research_status" ||
					// Pure projection over already-returned candidates: no
					// native calls, no acquisition, no observable change.
					id === "browser_media_present"
				) {
					return ["browser", "project_validate"];
				}
				return ["browser"];
			}
			return ["project_read"];
		}
		default:
			return ["project_read"];
	}
}

/** Read-only = it observes state without changing anything observable. */
function readOnlyFor(cap: Capability, families: CapabilityFamily[]): boolean {
	if (families.length === 0) return false;
	if (cap.destructive) return false;
	const id = cap.id;
	if (/^(get_|list_|search_|analyze_|goto_)/.test(id)) return true;
	if (id === "explain_editor") return true;
	// `browser_perceive` reads the page without changing anything, and
	// `browser_hover` only moves the pointer - neither mutates the page. Getting
	// this wrong in the permissive direction lets a profile treat an action as
	// safe; getting it wrong the other way makes the catalog useless.
	if (
		id === "browser_observe" ||
		id === "browser_wait" ||
		id === "browser_perceive"
	) {
		return true;
	}
	if (id === "browser_hover") return true;
	if (id === "preview_media" || id === "get_media_details") return true;
	if (families.includes("project_read")) return true;
	if (families.includes("visual_inspection")) return true;
	return false;
}

function abortableFor(cap: Capability, families: CapabilityFamily[]): boolean {
	const id = cap.id;
	if (families.includes("browser")) return true;
	if (
		/^(web_search|research_extract|search_media|download_and_import|transcribe_media|export_video|set_export_quality|export_connector_package|browser_download)$/.test(
			id,
		)
	) {
		return true;
	}
	if (cap.destructive) return false;
	return false;
}

function requiresVisionFor(id: string): boolean {
	return id === "inspect_frame";
}

function browserRelatedFor(families: CapabilityFamily[]): boolean {
	return families.includes("browser");
}

/** Families whose execution writes editor state (undo batch / media library). */
const EDITOR_STATE_FAMILIES = new Set<CapabilityFamily>([
	"timeline_edit",
	"clip_edit",
	"track_edit",
	"transform",
	"keyframe",
	"color",
	"mask",
	"text",
	"audio",
	"effect",
	"transition",
	"marker",
	"selection",
	"media_library",
	"sequence",
	"captions",
	"transcription",
	"render",
	"export",
	"transport",
	"view",
]);

function mutatesEditorFor(
	readOnly: boolean,
	families: CapabilityFamily[],
): boolean {
	if (readOnly) return false;
	return families.some((f) => EDITOR_STATE_FAMILIES.has(f));
}

function mediaRelatedFor(
	cap: Capability,
	families: CapabilityFamily[],
): boolean {
	return (
		families.includes("media_search") ||
		families.includes("media_library") ||
		cap.category === "media" ||
		cap.resolver === "upload"
	);
}

// ── catalog construction ─────────────────────────────────────────────────────

function buildCatalog(): Record<string, ToolCatalogEntry> {
	const out: Record<string, ToolCatalogEntry> = {};
	for (const cap of CAPABILITIES) {
		const families = familiesFor(cap);
		if (families.length === 0) continue;
		const readOnly = readOnlyFor(cap, families);
		out[cap.id] = {
			name: cap.id,
			families,
			readOnly,
			mutatesEditor: mutatesEditorFor(readOnly, families),
			mutatesBrowser: families.includes("browser") && !readOnly,
			approval: cap.approval,
			browserRelated: browserRelatedFor(families),
			mediaRelated: mediaRelatedFor(cap, families),
			requiresVision: requiresVisionFor(cap.id),
			requiresToolCalling: true,
			abortable: abortableFor(cap, families),
			nl: cap.nl,
			status: cap.status,
		};
	}
	return out;
}

export const TOOL_CATALOG: Record<string, ToolCatalogEntry> = buildCatalog();

export function catalogEntry(name: string): ToolCatalogEntry | undefined {
	return TOOL_CATALOG[name];
}

/** Every tool that belongs to a capability family (unordered, deduplicated). */
export function familyMembers(family: CapabilityFamily): string[] {
	const out: string[] = [];
	for (const entry of Object.values(TOOL_CATALOG)) {
		if (entry.families.includes(family)) out.push(entry.name);
	}
	return out;
}

/** Family membership of a tool; empty array when unknown/excluded. */
export function toolFamilies(name: string): CapabilityFamily[] {
	return TOOL_CATALOG[name]?.families ?? [];
}

/** Catalog entries carrying a capability family (excludes ui-only gaps). */
export function catalogEntries(): ToolCatalogEntry[] {
	return Object.values(TOOL_CATALOG);
}

/** Cross-check helper: does the capability map know this id? */
export function capabilityOf(id: string): Capability | undefined {
	return CAPABILITY_BY_ID[id];
}
