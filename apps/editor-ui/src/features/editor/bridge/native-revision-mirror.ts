/**
 * bridge/native-revision-mirror.ts
 *
 * Lock 3 revision mirror (plan V2 Phase 1 REMAIN): the shell publishes
 * `octavius://project-changed { revision, changed }` after every applied
 * content mutation (transport-only mirrors never publish). This module is
 * the read-only subscriber.
 *
 * DELIBERATE SCOPE: the event carries the revision, not the project. The
 * mirror records it and refreshes the CHEAP history snapshot (availability
 * + revision, two small IPCs) — it never fetches the whole project per
 * event. Full hydration (`getProject` + local `LOAD_PROJECT`) happens at
 * explicit gesture boundaries owned by the callers that mutated (undo,
 * redo, paste, open, drop), where the fresh ids/selection are actually
 * needed.
 *
 * THE `changed` SLICES (Lock 3 completion)
 * ----------------------------------------
 * `changed` names the `Project` fields the mutation could touch (`clips`,
 * `tracks`, `ui`, ...), computed in Rust from the command variant alone. It
 * is an OVER-approximation, not a diff — see
 * `rust/engine/crates/octavius-app/src/changed_slices.rs`. The mirror
 * records the last observed slices so a future selective-hydration caller
 * can decide which sub-state is worth re-reading; the whole-project token
 * `["project"]` means the mutation replaced state wholesale (load / undo /
 * redo / batch close), so no slice may be assumed intact.
 *
 * A subscriber that ignores `changed` behaves exactly as before — the
 * revision check below is the only correctness gate. The slices are
 * additive information, never a precondition.
 */

import {
	listenNativeEvent,
	type UnlistenFn,
} from "./native-event-bridge";
import { refreshNativeHistoryState } from "./native-history-state";

/** `ProjectChanged` wire shape (Rust struct, serde field names verbatim). */
export interface NativeProjectChanged {
	revision: number;
	changed: string[];
	/**
	 * Audio-plan structure watermark. Advances only for structural audio
	 * changes; continuous effect/volume/keyframe updates leave it unchanged.
	 * Optional so older fixtures and events remain readable.
	 */
	audio_revision?: number;
}

/** The whole-project slice token: every other slice must be assumed stale. */
export const WHOLE_PROJECT_SLICE = "project";

/** Injectable seams so the mirror is testable without Tauri. */
export interface RevisionMirrorDeps {
	listen: (
		event: string,
		handler: (payload: NativeProjectChanged) => void,
	) => UnlistenFn | null;
	refreshHistory: () => Promise<unknown>;
}

const defaultDeps: RevisionMirrorDeps = {
	listen: (event, handler) =>
		listenNativeEvent<NativeProjectChanged>(event, (payload) => handler(payload)),
	refreshHistory: () => refreshNativeHistoryState(),
};

let lastSeenRevision = 0;
let lastSeenAudioRevision = 0;
let lastSeenSlices: string[] = [];

export type NativeProjectChangedListener = (
	payload: NativeProjectChanged,
) => void;

const projectChangedListeners = new Set<NativeProjectChangedListener>();

/**
 * Observe native `project-changed` revisions (content mutations only —
 * transport mirrors never publish). Used by the paused-preview refresher so
 * an edit cannot leave the previous revision's pixels on screen.
 */
export function subscribeNativeProjectChanged(
	listener: NativeProjectChangedListener,
): () => void {
	projectChangedListeners.add(listener);
	return () => {
		projectChangedListeners.delete(listener);
	};
}

/** The newest native revision observed (0 = nothing observed yet). */
export function getLastSeenNativeRevision(): number {
	return lastSeenRevision;
}

/**
 * The newest audio-plan structure revision. Continuous volume/effect/keyframe
 * updates deliberately do not advance this, so the audio driver never rebuilds
 * a live session for a slider.
 */
export function getLastSeenAudioRevision(): number {
	return lastSeenAudioRevision;
}

/**
 * The slices reported for the newest observed revision. Empty until the
 * first event. Read-only: callers must not mutate the returned array.
 */
export function getLastSeenChangedSlices(): readonly string[] {
	return lastSeenSlices;
}

/**
 * True when the last mutation replaced state wholesale (`["project"]`), so
 * no individual slice may be assumed intact.
 */
export function lastChangeWasWholeProject(): boolean {
	return lastSeenSlices.includes(WHOLE_PROJECT_SLICE);
}

/** True when the last mutation could have touched `slice`. */
export function lastChangeTouchedSlice(slice: string): boolean {
	return lastChangeWasWholeProject() || lastSeenSlices.includes(slice);
}

/** Test-only reset for the module revision watermark. */
export function __resetRevisionMirrorForTests(): void {
	lastSeenRevision = 0;
	lastSeenAudioRevision = 0;
	lastSeenSlices = [];
}

/**
 * Normalise the wire `changed` field: a non-array or an array with no usable
 * strings degrades to the whole-project token, never to an empty list — an
 * empty list would falsely claim "nothing changed" (Lock 7: never lie in the
 * direction that loses data).
 */
function normaliseSlices(changed: unknown): string[] {
	if (!Array.isArray(changed)) return [WHOLE_PROJECT_SLICE];
	const slices = changed.filter(
		(s): s is string => typeof s === "string" && s.length > 0,
	);
	return slices.length > 0 ? slices : [WHOLE_PROJECT_SLICE];
}

/**
 * Subscribe to the shell's project-changed events. Returns null off-shell
 * (web build: no surface, no subscription). Stale (non-advancing)
 * revisions refresh nothing. Failures refreshing the snapshot are reported
 * (Lock 7), never thrown into the event path.
 */
export function installNativeRevisionMirror(
	deps: RevisionMirrorDeps = defaultDeps,
): UnlistenFn | null {
	return deps.listen("octavius://project-changed", (payload) => {
		if (!payload || typeof payload.revision !== "number") return;
		if (payload.revision <= lastSeenRevision) return;
		lastSeenRevision = payload.revision;
		if (typeof payload.audio_revision === "number") {
			lastSeenAudioRevision = payload.audio_revision;
		}
		lastSeenSlices = normaliseSlices(payload.changed);
		for (const listener of [...projectChangedListeners]) {
			try {
				listener({
					revision: payload.revision,
					changed: lastSeenSlices,
					audio_revision: lastSeenAudioRevision,
				});
			} catch {
				// A preview-refresh listener must never break history sync.
			}
		}
		void deps.refreshHistory().catch((error: unknown) => {
			console.error("[native-revision-mirror] history refresh failed", error);
		});
	});
}
