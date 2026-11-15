/**
 * Run-scoped capability grant (locked plan 03.2, INVARIANT G).
 *
 * The capability planner runs before EVERY model call and re-derives profiles
 * from the latest plannable text. On its own that makes the grant volatile:
 *
 *   "find me a sunset video"  → deep_browser + media
 *   "the second one"         → no browser words at all → grant collapses
 *   "download it"            → grant rebuilt again, differently
 *
 * A multi-step workflow then loses the very capability it needs. This module
 * makes the grant MONOTONIC: seeded once per run, grown by escalation, and
 * released when the run ends. It can only ever gain profiles.
 */

/** Canonical profile ordering, so grants read deterministically. */
const PROFILE_ORDER = [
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
] as const;

const rank = (p: string): number => {
	const i = (PROFILE_ORDER as readonly string[]).indexOf(p);
	return i === -1 ? PROFILE_ORDER.length : i;
};

const grants = new Map<string, Set<string>>();

function order(set: Set<string>): string[] {
	return [...set].sort((a, b) => rank(a) - rank(b) || a.localeCompare(b));
}

/** Seed the grant for a run. Repeated calls union, never replace. */
export function initRunGrant(
	runId: string | null | undefined,
	profiles: readonly string[],
): string[] {
	if (!runId) return order(new Set(profiles));
	const cur = grants.get(runId) ?? new Set<string>();
	for (const p of profiles) cur.add(p);
	grants.set(runId, cur);
	return order(cur);
}

/**
 * Merge a fresh plan (or an escalation request) into the live grant.
 *
 * GROWS ONLY. This is the invariant that keeps "the second one" able to click
 * in the browser it opened one step earlier.
 */
export function escalateGrant(
	runId: string | null | undefined,
	profiles: readonly string[],
): string[] {
	return initRunGrant(runId, profiles);
}

/** Current grant for a run, or null when the run has none. */
export function getRunGrant(runId: string | null | undefined): string[] | null {
	if (!runId) return null;
	const cur = grants.get(runId);
	return cur ? order(cur) : null;
}

export function hasRunGrant(runId: string | null | undefined): boolean {
	return getRunGrant(runId) !== null;
}

/** End of run: the grant dies with it, so the next task re-plans cleanly. */
export function releaseRunGrant(runId: string | null | undefined): void {
	if (!runId) return;
	grants.delete(runId);
}

/** Test-only reset. */
export function __resetRunGrantsForTests(): void {
	grants.clear();
}
