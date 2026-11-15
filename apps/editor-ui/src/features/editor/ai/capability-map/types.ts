/**
 * Editor Capability Parity Map — SINGLE SOURCE OF TRUTH.
 *
 * Canonical inventory of every meaningful state-changing (and read-only)
 * operation a human user can perform in the editor, mapped to the engine
 * command that backs it, the AI tool that exposes it, and the approval
 * policy / slash alias for it.
 *
 * Derived consumers (all read from here "where practical"):
 *   - approval-policy.ts  -> APPROVAL_REQUIRED_TOOLS (from `approval: true`)
 *   - tool descriptions   -> `description`
 *   - slash-commands.ts    -> command table (from `slash`)
 *   - docs / audit        -> this file
 *
 * The engine remains the source of truth for *behavior*; this map is the
 * source of truth for *coverage*. No capability is invented by the AI — every
 * `engineApi` points at a real command in src/features/editor/engine.
 *
 * status legend:
 *   implemented -> tool exists and works
 *   partial     -> tool exists but missing params/coverage
 *   bug         -> tool exists but behaves incorrectly vs the UI/engine
 *   missing     -> no tool yet (to be implemented)
 *   ui-only     -> a user action that is explicitly NOT exposed to the agent
 *                  (pure navigation, disabled in UI, or non-state-changing)
 */

export type CapabilityCategory =
	| "read"
	| "transport"
	| "clip"
	| "track"
	| "caption"
	| "text"
	| "effect"
	| "transition"
	| "marker"
	| "media"
	| "selection"
	| "view"
	| "project"
	| "sequence"
	| "keyframe"
	| "grading"
	| "render"
	| "help"
	| "research"
	| "agent";

export type ResolverKind =
	| "clip"
	| "track"
	| "upload"
	| "marker"
	| "caption"
	| "none";

export type CapabilityStatus =
	| "implemented"
	| "partial"
	| "bug"
	| "missing"
	| "ui-only";

export interface Capability {
	/** Must match the AI tool name when a tool exists. */
	id: string;
	category: CapabilityCategory;
	label: string;
	description: string;
	/** Real engine command(s) in src/features/editor/engine. */
	engineApi: string;
	resolver: ResolverKind;
	destructive: boolean;
	/** Implies the tool is gated by APPROVAL_REQUIRED_TOOLS. */
	approval: boolean;
	/** Slash alias (without leading "/"), or null if no alias. */
	slash: string | null;
	/** Resolvable from a natural-language reference (clip/track/upload name, etc.). */
	nl: boolean;
	/** Tool verifies the outcome against engine state after executing. */
	verify: boolean;
	/** Executes as a single undoable editor operation. */
	undo: boolean;
	status: CapabilityStatus;
	note?: string;
}
