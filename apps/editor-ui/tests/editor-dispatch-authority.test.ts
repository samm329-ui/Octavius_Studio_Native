/**
 * editor-dispatch-authority.test.ts
 *
 * The ONE native mutation boundary.
 *
 * In the desktop shell the Rust store owns the project: a render-affecting
 * edit that never reaches Rust makes the editor show one thing and the
 * Program Monitor show another, forever, with no error anywhere. The
 * dispatch facade (`bridge/dispatch-facade.ts`) is that boundary — it applies
 * the optimistic local leg and mirrors the same command into Rust.
 *
 * A direct `engineStore.dispatch(...)` bypasses it. This test is the
 * ratchet that keeps the boundary from eroding:
 *
 *   * a file that is NOT listed below, or that grows one more direct
 *     dispatch, FAILS — a new bypass cannot be introduced;
 *   * the listed files are the audited remainder, each with a stated reason.
 *     The list is a work list, not a blessing: every entry is a place where
 *     the native store may still miss the edit.
 *
 * The counts are exact, so removing a bypass is a visible improvement and
 * adding one is a visible regression.
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative, sep } from "node:path";

const EDITOR_ROOT = join(process.cwd(), "src", "features", "editor");

/**
 * Files that may hold direct `engineStore.dispatch(` calls, with the exact
 * number of sites each currently holds.
 *
 * TIER A — legitimately exempt. The facade itself, the store, the
 * persistence round-trip and the two module-level facade-bound helpers
 * exist precisely to talk to the store directly.
 *
 * TIER B — audited remainder. Mutations that still bypass the facade. Each
 * one is a place where the native store may still miss the edit, and each
 * carries a stated reason for staying direct.
 */
const ALLOWED_DIRECT_DISPATCH: Record<string, number> = {
	// ── TIER A: the boundary itself and the store internals ──────────────
	"bridge/dispatch-facade.ts": 2, // the facade's own local legs
	"bridge/native-authority-hydrate.ts": 1, // re-hydrate from Rust truth
	"data/caption-template-apply.ts": 1, // facade bound at module level
	"hooks/use-timeline-events.ts": 1, // facade bound at module level

	// ── TIER B: audited remainder ───────────────────────────────────────
	"ai/runtime/agent-tasks.ts": 1, // agent task-level undo/redo snapshot replay (web/off-shell path only)
	"editor.tsx": 1, // boot-time project load (native hydrate owns the copy)
	// The paste fallback is the LOCAL half of a hand-rolled native batch
	// mirror (one native undo entry). Mirroring it through the facade would
	// replay every ADD_CLIP outside that batch, and the Rust reducer
	// declines an ADD_CLIP whose lane does not exist yet.
	"menu-bar.tsx": 2,
	// The move gesture: the per-frame flush is a LOCAL projection only (a
	// dispatch per animation frame would mean 60 native batches a second), and
	// `finalizeDrag` mirrors the committed commands to Rust as ONE batch
	// (`mirrorGestureToNative`) — the same hand-rolled-batch shape as
	// menu-bar.tsx above. The new-lane drop and the overwrite plan are the two
	// legs of that commit, so they apply locally and travel in the batch.
	// The Source Monitor insert/overwrite gesture is a hand-rolled batch, like
	// `timeline/timeline-drag-session.ts`: the whole edit is applied to the
	// local projection inside ONE engine batch (beginBatch → dispatch → endBatch)
	// and then replayed to Rust in ONE native batch via `replayRecordedBatch`.
	// The two direct dispatches are that local batch, not an unmirrored bypass.
	"panels/source-monitor/source-edit.ts": 2,
	// The throttled playhead / transport ECHO of the clock the native side already owns:
	// mirroring it back would re-anchor the Rust clock and cancel in-flight
	// preview renders at the echo rate. `native-transport-driver` holds three
	// such echoes (first application + the optimistic pause/seek/resume paths),
	// all `setPlaying(..., { skipHistory: true })`.
	"player/live-playhead.ts": 1,
	"player/native-transport-driver.ts": 3,
	"scene/preview-transport.tsx": 1,
	// Not yet migrated (other work packages own these paths).
	"menu-item/captions.tsx": 1,
	"timeline/auto-cut-silence-panel.tsx": 1,
	// The keyframe store's per-key ops are a hand-rolled native mirror too
	// (octavius_keyframe_* endpoints). The local half applies the whole-track
	// SET_KEYFRAME_TRACK projection; sending it through the facade as well
	// would write the native store twice and cost two undo entries per edit
	// (K1). Only the local leg is direct; the native leg is the per-key router.
	"store/use-keyframe-store.ts": 1,
	"timeline/items/clip-spectrogram.tsx": 1,
};

const DISPATCH_PATTERN = /engineStore\.dispatch\(/g;

// These local drafts are committed through scoped native projection batches.
// Keep the exception limited to the exact call sites and verify their shape.
const LOCAL_DRAFTS: Record<string, string> = {
	"curves/use-curve-staging.ts": "engineStore.dispatch(setKeyframeTrack(clipId, property, track), { skipHistory: true })",
	"timeline/timeline-drag-session.ts": "engineStore.dispatch(command, { skipHistory: isNativeShell() })",
	"timeline/timeline-trim-handler.ts": "engineStore.dispatch(command, { skipHistory: true })",
};

function listSourceFiles(dir: string, out: string[] = []): string[] {
	for (const entry of readdirSync(dir)) {
		const full = join(dir, entry);
		const stat = statSync(full);
		if (stat.isDirectory()) {
			if (entry === "__tests__" || entry === "node_modules") continue;
			listSourceFiles(full, out);
			continue;
		}
		if (!/\.(ts|tsx)$/.test(entry)) continue;
		if (/\.(test|spec)\.(ts|tsx)$/.test(entry)) continue;
		out.push(full);
	}
	return out;
}

test("no production editor source dispatches outside the audited allow-list", () => {
	const counts = new Map<string, number>();
	for (const file of listSourceFiles(EDITOR_ROOT)) {
		const text = readFileSync(file, "utf8");
		const matches = text.match(DISPATCH_PATTERN);
		if (!matches || matches.length === 0) continue;
		const rel = relative(EDITOR_ROOT, file).split(sep).join("/");
		if (LOCAL_DRAFTS[rel]) {
			assert.equal(matches.length, 1, `${rel} must have exactly one local draft dispatch`);
			assert.ok(text.includes(LOCAL_DRAFTS[rel]), `${rel} must suppress native-authority history`);
			assert.match(text, /nativeProjectionTransactions|commitProjectionBatch/, `${rel} needs a scoped commit`);
			continue;
		}
		counts.set(rel, matches.length);
	}

	const unexpected: string[] = [];
	for (const [rel, count] of counts) {
		const allowed = ALLOWED_DIRECT_DISPATCH[rel];
		if (allowed === undefined) {
			unexpected.push(
				`${rel} holds ${count} direct engineStore.dispatch() call(s) and is not on the allow-list — ` +
					"route it through dispatchEditorCommand()/dispatchEditorCommands() and add it to the " +
					"allow-list only if it is genuinely exempt",
			);
			continue;
		}
		if (allowed !== count) {
			unexpected.push(
				`${rel} holds ${count} direct engineStore.dispatch() call(s), the allow-list says ${allowed} — ` +
					(count < allowed
						? "good news: migrate the remaining sites and lower the number"
						: "REGRESSION: a new direct dispatch was added here"),
			);
		}
	}

	// Files that are on the allow-list but no longer hold any direct dispatch
	// have been migrated — that is progress, not a failure, but the list must
	// be tightened so a later re-introduction is caught.
	const stale = Object.keys(ALLOWED_DIRECT_DISPATCH).filter(
		(rel) => !counts.has(rel),
	);

	assert.deepEqual(
		unexpected,
		[],
		"the native mutation boundary must not erode:\n" + unexpected.join("\n"),
	);
	assert.deepEqual(
		stale,
		[],
		"these allow-list entries hold no direct dispatch any more — remove them so a " +
			"re-introduction is caught: " + stale.join(", "),
	);
});

test("the facade is the only place that may talk to the store directly", () => {
	// The facade must keep its own local legs: they are the boundary's
	// implementation, not a bypass of it.
	const facade = readFileSync(join(EDITOR_ROOT, "bridge", "dispatch-facade.ts"), "utf8");
	assert.ok(
		/engineStore\.dispatch\(/.test(facade),
		"the facade must keep dispatching to the local store",
	);
	assert.ok(
		/export const dispatchEditorCommand =/.test(facade),
		"the module-level dispatcher must stay exported for non-React modules",
	);
	assert.ok(
		/export function createEditorBatchDispatcher\(/.test(facade),
		"the ordered batch dispatcher must stay exported",
	);
});
