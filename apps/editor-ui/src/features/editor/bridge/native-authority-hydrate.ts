/**
 * bridge/native-authority-hydrate.ts
 *
 * Shared post-gesture hydration for native-authority flows (plan V2
 * Phases 2–3 cutover: undo, redo, paste, open).
 *
 * SEQUENCE (every step is load-bearing):
 *   1. TS-local `LOAD_PROJECT` with `skipHistory` — the Rust reducer rejects
 *      LoadProject by design, so a facade round-trip would be a pointless
 *      IPC returning false. `skipHistory` keeps the dead TS stacks from
 *      growing (they are reset next).
 *   2. `resetHistory()` — the TS stacks describe edits the native store has
 *      already superseded; keeping them would let a later local undo restore
 *      a state neither store owns.
 *   3. Keyframe re-hydration (module mirror outside the project JSON shape).
 *   4. Clock sync — undo/redo/paste rewrite playhead-adjacent truth outside
 *      the transport commands.
 *   5. Audio freshness reset — the mixed buffer describes the pre-hydrate
 *      project; the next play must re-render.
 *   6. History snapshot refresh — undo/redo buttons read native truth in
 *      the shell. Rejections propagate to the caller (Lock 7 reporting).
 *   7. Matte preview staging (queued, never awaited) — the native renderer
 *      reads matte frames from disk, so every project swap has to re-deliver
 *      what its clips reference. Fire-and-forget: opening a project must not
 *      wait on a frame transfer.
 */

import { engineStore } from "../engine/engine-core";
import { hydrateFromProject } from "../store/use-keyframe-store";
import { syncStoreTruthToNativeClock } from "../player/native-transport-driver";
import { markNativeAudioStale } from "../player/native-audio-driver";
import { refreshNativePreviewNow } from "../player/native-preview-scrub";
import { refreshNativeHistoryState } from "./native-history-state";
import { isNativeAuthority } from "./native-authority";
import { isNativeShell } from "./native-event-bridge";
import { fenceProjectSwitch, nativePersistenceClient } from "./native-persistence-client";
import { pvLog } from "./preview-diag";

/**
 * Apply Rust project truth to the local stores after a native-authority
 * gesture. Resolves after the history snapshot refreshes.
 */
export async function hydrateFromNativeProject(
	project: Record<string, unknown>,
): Promise<void> {
	fenceProjectSwitch();
	await applyNativeProject(project);
}

/** Reconcile an edit without advancing the project-switch mailbox epoch. */
export function reconcileNativeProjection(
	project: Record<string, unknown>,
	isCurrent: () => boolean,
): void {
	if (!isCurrent()) return;
	void applyNativeProject(project).catch((error: unknown) => {
		console.error("[native-projection] hydrate failed", error);
	});
}

async function applyNativeProject(project: Record<string, unknown>): Promise<void> {
	engineStore.dispatch(
		{ type: "LOAD_PROJECT", payload: { project } } as never,
		{ skipHistory: true },
	);
	engineStore.resetHistory();
	const keyframes = (project as { keyframesByClip?: Record<string, never> })
		.keyframesByClip;
	hydrateFromProject(keyframes as never);
	syncStoreTruthToNativeClock();
	markNativeAudioStale();
	await refreshNativeHistoryState();
	// Step 7: hand the rotoscope frames the native preview renders from. The
	// dynamic import keeps the rotoscope layer off this module's static edges
	// and the transfer off the open/undo path — a project swap never waits on it.
	void import("../rotoscope/bridge/matte-preview-stager")
		.then((stager) => stager.scheduleMattePreviewStage("hydrate"))
		.catch(() => {});
}

/** Injectable seams for decline reconciliation (testable without Tauri). */
export interface DeclineReconcileDeps {
	/** Read authoritative Rust project truth (`null` = unavailable). */
	getProject: () => Promise<Record<string, unknown> | null>;
	/** Apply Rust truth to the local stores (full hydrate). */
	hydrate: (project: Record<string, unknown>) => Promise<void>;
	/** Request a fresh preview frame after reconciliation. */
	refreshPreview: () => void;
	/** Whether Rust is the sole writer (local leg is preview-only). */
	isAuthority: () => boolean;
	/** Receives reconcile failures (never silent, never thrown). */
	reportError: (error: unknown) => void;
}

const defaultDeclineDeps: DeclineReconcileDeps = {
	getProject: () => nativePersistenceClient.getProject(),
	hydrate: hydrateFromNativeProject,
	refreshPreview: () => refreshNativePreviewNow({ hardCancel: false, reason: "manual" }),
	isAuthority: isNativeAuthority,
	reportError: (error: unknown) => {
		console.error("[native-reconcile] declined-command reconcile failed", error);
	},
};

/**
 * Reconcile a render-affecting command the Rust reducer declined.
 *
 * The local leg applied optimistically while Rust kept the old value, and —
 * critically — a decline publishes NO `project-changed` event, so without
 * this the mirror would diverge forever. Under native authority the fix is
 * a full hydrate from Rust truth (TS stacks are already dead there) plus a
 * fresh preview render from the accepted revision. Outside authority the
 * local store is a co-writer, so only the preview is refreshed to
 * authoritative pixels and the decline report (facade) stands as the record.
 */
export async function reconcileNativeDecline(
	commandType: string,
	deps: DeclineReconcileDeps = defaultDeclineDeps,
): Promise<void> {
	try {
		if (isNativeShell()) {
			pvLog(`reconcile declined ${commandType}: re-reading authoritative project`);
		}
		if (!deps.isAuthority()) {
			deps.refreshPreview();
			return;
		}
		const project = await deps.getProject();
		if (project === null) {
			throw new Error(`authoritative project unavailable after declined ${commandType}`);
		}
		await deps.hydrate(project);
		deps.refreshPreview();
	} catch (error) {
		deps.reportError(error);
	}
}
