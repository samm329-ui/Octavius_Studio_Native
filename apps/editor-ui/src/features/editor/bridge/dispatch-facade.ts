/**
 * bridge/dispatch-facade.ts
 *
 * THE one dispatch boundary (NATIVE_MIGRATION_PLAN_V2 Lock 1).
 *
 * RULE: the UI builds an editor intent exactly as today (via
 * `engine/commands.ts` factories) and calls ONE function. That function — and
 * nothing else in the UI — decides whether the intent executes on the Rust
 * store, the web TypeScript store, or both during migration.
 *
 * ```text
 * command (frozen { type, payload } from commands.ts)
 *   -> dispatchEditorCommand
 *        -> YES native shell: local TS dispatch (responsive UI, migration
 *           mirror) + invokeNative("octavius_dispatch") via the content router
 *        -> NO  native shell: local TS dispatch only (web product untouched)
 * ```
 *
 * WHY NOT `invokeNative` IN EVERY FACTORY: platform logic in 100+ factories
 * spreads the branch everywhere and blinds the wiring gate. The gate scans for
 * the `invoke("octavius_dispatch")` literal, which lives in exactly one place
 * (`native-content-driver.ts`) and is reused here — this file adds no new
 * command literal.
 *
 * ORDERING (additive contract, same as the driver it replaces at call sites):
 * the local dispatch runs FIRST and synchronously, so a broken shell can never
 * break the web editor. The native leg is awaited by the caller only when it
 * needs the outcome (e.g. hydrate afterwards); otherwise it is fire-and-forget
 * with failures reported, never swallowed (Lock 7: explicit degraded, never
 * silent).
 *
 * LOCK 2 FINAL STATE — RUST IS THE SOLE WRITER
 * --------------------------------------------
 * `bridge/native-authority.ts` decides whether the process is in `mirror`
 * mode (migration: the local TS dispatch is a real co-writer) or
 * `native-authority` mode (final: Rust owns state). Under native authority the
 * local leg still runs — the UI cannot await IPC per keystroke — but it runs
 * as a NON-UNDOABLE OPTIMISTIC PREVIEW: Rust history owns undo, so the local
 * stacks must not grow in parallel, and the Rust revision supersedes the local
 * projection at the next hydrate boundary. That is the whole of the change:
 * one branch here, not at 100+ call sites.
 */

import { isNativeShell } from "./native-event-bridge";
import { isNativeAuthority } from "./native-authority";
import { isNativelyRoutable } from "./native-command-scope";
import { getProjectSwitchGeneration, isProjectSwitchInProgress } from "./project-switch";
import { nativeProjectionTransactions, type ProjectionTransaction } from "./native-projection-transactions";
import { getLastSeenNativeRevision } from "./native-revision-mirror";
import { pvLog, pvWarn } from "./preview-diag";
import { withMdsDispatchTrace } from "./mds-client";
import { syncAudioClipPan, syncAudioClipVolume } from "./audio-param-sync";

/** Apply live audio parameters only after the project edit commits. Session
 * reconstruction reads these same values from the authoritative project.
 */
function syncCommittedClipAudio(command: EditorCommand): void {
	if (command.type !== "UPDATE_CLIP") return;
	const { clipId, details } = command.payload;
	if (!details) return;
	if (typeof details.volume === "number" && Number.isFinite(details.volume)) {
		syncAudioClipVolume(clipId, details.volume);
	}
	if (typeof details.pan === "number" && Number.isFinite(details.pan)) {
		syncAudioClipPan(clipId, details.pan);
	}
}
import {
	nativeContentRouter,
	NativeBatchNotCommitted,
	type NativeContentRouter,
	type RevisionFence,
	type TransactionReceipt,
} from "./native-content-driver";
import type { EditorCommand, Project } from "../engine/engine-core";
import { engineStore } from "../engine/engine-core";
import { isBlockedDuringPreview } from "../preview-mode";

/** Synchronous local dispatch (the TS EngineStore path). */
export type LocalDispatch = (
	command: EditorCommand,
	opts?: { skipHistory?: boolean },
) => void;

/** Extra knobs per dispatch; all optional. */
export interface FacadeDispatchOpts {
	skipHistory?: boolean;
	/** Receives native-leg failures. Defaults to console.error (never silent). */
	onNativeError?: (error: unknown) => void;
}

/**
 * PREVIEW_FIX 3.1 — commands whose native decline is a harmless no-op
 * (transport mirrors, view state, history navigation). Everything else
 * routable is render-affecting: a `false` from the Rust reducer means the
 * optimistic local mirror diverged from authoritative state and must be
 * reported, never swallowed. Reconciliation is ACTIVE, not event-driven —
 * a decline publishes no `project-changed`, so the facade re-reads
 * authoritative truth (`reconcileNativeDecline`) instead of waiting for an
 * event that will never come.
 */
const HARMLESS_DECLINE_TYPES: ReadonlySet<string> = new Set([
	"SET_PLAYHEAD",
	"SET_SELECTION",
	"SET_ZOOM",
	"SET_SCROLL",
	"SET_PANEL",
	"SET_MARKERS",
	"UNDO",
	"REDO",
]);

export function isRenderAffectingCommand(command: { readonly type: string }): boolean {
	return !HARMLESS_DECLINE_TYPES.has(command.type);
}

/** Injected seams so the facade is testable without Tauri or React. */
export interface FacadeDeps {
	isShell: () => boolean;
	/** Lock 2: true when Rust is the sole writer (local leg becomes preview-only). */
	isAuthority: () => boolean;
	router: Pick<NativeContentRouter, "dispatch"> &
		Partial<
			Pick<
				NativeContentRouter,
				"dispatchFenced" | "batchCommands" | "batchBegin" | "batchEnd" | "batchCancel"
			>
		>;
	reportError: (error: unknown) => void;
	/**
	 * Reconcile a declined render-affecting command (re-hydrate + refresh).
	 * Default re-reads authoritative Rust truth; tests inject a spy.
	 */
	reconcileDecline?: (commandType: string, generation?: number) => void;
	/**
	 * Hydrate directly from a canonical `ProjectEnvelope` after a fenced
	 * divergence or uncertain-outcome resync.
	 */
	hydrateEnvelope?: (project: Record<string, unknown>) => void;
}

const defaultDeps: FacadeDeps = {
	isShell: isNativeShell,
	isAuthority: isNativeAuthority,
	router: nativeContentRouter,
	reportError: (error: unknown) => {
		console.error("[dispatch-facade] native dispatch failed", error);
	},
	// A decline publishes NO project-changed event, so without this the
	// optimistic local mirror would diverge forever. Dynamic import: the
	// static edge stays hydrate → facade-free (this module never statically
	// imports the hydrate module), and a failed import degrades to the
	// decline report above rather than breaking dispatch.
	reconcileDecline: (_commandType: string, generation?: number) => {
		nativeProjectionTransactions.request(generation);
	},
};

/**
 * In-flight native legs (AX-1/AX-6): AI tools historically fire-and-forget
 * `dispatchEditorCommand(...)` and hardcode `verified: true`, so a Rust
 * decline was invisible to the model. Every native-leg promise created by
 * the dispatchers below is tracked here; the agent envelope drains after
 * each tool and overrides the result when any leg declined or failed.
 * Off-shell early returns (`null`, no native leg) are not tracked.
 */
const pendingNativeDispatches = new Set<Promise<boolean | null>>();

function trackNativeDispatch(
	tracked: Promise<boolean | null>,
	transaction: ProjectionTransaction,
): Promise<boolean | null> {
	pendingNativeDispatches.add(tracked);
	const cleanup = () => {
		pendingNativeDispatches.delete(tracked);
		nativeProjectionTransactions.settle(transaction);
	};
	void tracked.then(cleanup, cleanup);
	return tracked;
}

function commandProjectionTarget(command: EditorCommand): string {
	const payload = (command as { payload?: Record<string, unknown> }).payload ?? {};
	const clipId = typeof payload.clipId === "string" ? payload.clipId : null;
	if (clipId && typeof payload.effectId === "string") return `effect:${clipId}:${payload.effectId}`;
	if (clipId && typeof payload.property === "string") return `keyframe:${clipId}:${payload.property}`;
	if (clipId) return `clip:${clipId}`;
	return `command:${command.type}`;
}

/**
 * Await every currently in-flight native leg. Resolves `true` only when
 * each settled leg applied (`true`); a decline (`false`) or transport
 * failure (`null`) makes it `false`. With nothing pending, trivially true.
 */
export async function drainPendingNativeDispatches(): Promise<boolean> {
	if (pendingNativeDispatches.size === 0) return true;
	const settled = await Promise.allSettled([...pendingNativeDispatches]);
	return settled.every((r) => r.status === "fulfilled" && r.value === true);
}

/**
 * Task-level native batch (AX-6): group every dispatch of one agent task
 * into ONE Rust history entry, so one editor Undo reverts the whole task.
 * Commands still apply immediately (batchBegin…dispatch…batchEnd on the
 * router), so per-tool drain verification above stays meaningful.
 */
let nativeTaskBatchOpen = false;

export async function beginNativeTaskBatch(): Promise<void> {
	if (nativeTaskBatchOpen || !defaultDeps.isShell()) return;
	nativeTaskBatchOpen = true;
	try {
		await defaultDeps.router.batchBegin?.();
	} catch (error) {
		nativeTaskBatchOpen = false;
		defaultDeps.reportError(error);
	}
}

export async function endNativeTaskBatch(commit: boolean): Promise<void> {
	if (!nativeTaskBatchOpen) return;
	nativeTaskBatchOpen = false;
	try {
		if (commit) await defaultDeps.router.batchEnd?.();
		else await defaultDeps.router.batchCancel?.(true);
	} catch (error) {
		defaultDeps.reportError(error);
	}
}

/**
 * Build the single dispatcher over a local store dispatch.
 *
 * The returned function applies the command locally first, then — only inside
 * the native shell — mirrors it to Rust and resolves with the native outcome:
 * `true` applied, `false` declined as no-op, `null` no shell / failed.
 *
 * Under native authority the local leg is a non-undoable optimistic preview
 * (see the module header): undo/redo live in Rust, so growing the TS history in
 * parallel would create a second undo authority.
 */
/**
 * Frozen-command snapshot (integrated qualification, supersedes the old
 * same-object-identity contract): the command is deep-cloned ONCE at the
 * facade boundary, before either leg sees it. A caller that mutates its own
 * object after dispatch can therefore corrupt neither the local projection
 * (reducers share nested payload objects) nor the deferred native leg
 * (D16). Commands are plain JSON by contract; a payload that cannot be
 * cloned (live JS references — UI-only commands) keeps the original
 * reference instead of failing the edit, and is documented as not frozen.
 */
function snapshotCommand(command: EditorCommand): EditorCommand {
	try {
		return structuredClone(command) as EditorCommand;
	} catch {
		return command;
	}
}

export function createEditorDispatcher(
	dispatchLocal: LocalDispatch,
	deps: FacadeDeps = defaultDeps,
): (
	command: EditorCommand,
	opts?: FacadeDispatchOpts,
) => Promise<boolean | null> {
	return (command, opts) => {
		// Historical preview is strictly read-only. A render-affecting edit must
		// never mutate the live project (or try to mutate the historical one).
		// Harmless view/transport commands stay available so the monitor can be
		// inspected without leaving preview.
		if (isBlockedDuringPreview(command.type)) {
			const blocked = new Error(
				`editing is disabled during historical preview: ${command.type}`,
			);
			if (opts?.onNativeError) opts.onNativeError(blocked);
			else deps.reportError(blocked);
			return Promise.resolve(false);
		}
		// PROJECT SWITCH BARRIER (TL-D14 / B7.2): while Open/New/restore replaces
		// both stores, the UI still shows the outgoing project. A command built
		// from that state must not mutate the incoming one, and it must not be
		// applied locally either (the local mirror is about to be replaced).
		// Refused, not queued: the user can repeat the action once the switch
		// lands. See bridge/project-switch.ts for the full contract.
		if (isProjectSwitchInProgress()) return Promise.resolve(false);
		// Lock 2: under native authority the local reducer result is a preview,
		// never a committed edit — so it contributes no history entry and Rust
		// remains the only undo authority. The force is TOTAL (not `??`): a call
		// site asking for `skipHistory: false` is not asking for a second undo
		// stack, it is asking this command to be undoable *somewhere* — and in
		// native mode that somewhere is Rust. In every other mode the caller's
		// explicit preference is honoured exactly as before.
		const localSkipHistory = deps.isAuthority() ? true : (opts?.skipHistory ?? false);
		const frozenCommand = snapshotCommand(command);
		const projectionGeneration = getProjectSwitchGeneration();
		dispatchLocal(frozenCommand, { skipHistory: localSkipHistory });

		// COMMAND SCOPE: a UI/runtime-only command (a live JS reference payload —
		// SET_PLAYER_REF, SET_SCENE_MOVEABLE_REF) has no Rust representation, so
		// it stops here. The local dispatch above is the whole effect: that is
		// where the ref is stored. Sending it on produced
		// `invalid command: unknown variant` from serde, because Rust's
		// `EditorCommand` legitimately has no such variant.
		//
		// `null` is the correct outcome — the same "no native leg applies" signal
		// callers already handle for the web build. See `native-command-scope.ts`
		// for the rule and the contract test that derives it from both sides.
		if (!isNativelyRoutable(frozenCommand)) return Promise.resolve(null);

		if (!deps.isShell()) return Promise.resolve(null);
		const transaction = nativeProjectionTransactions.begin(commandProjectionTarget(frozenCommand), getLastSeenNativeRevision());
		const transactionId = nativeProjectionTransactions.prepareCommit(transaction)!;

		const dispatchFenced = deps.router.dispatchFenced;
		if (dispatchFenced) {
			return trackNativeDispatch(
				withMdsDispatchTrace(frozenCommand.type, () =>
					dispatchFenced.call(deps.router, frozenCommand, {
						transactionId,
						onResync: (envelope) => {
							if (deps.hydrateEnvelope) {
								deps.hydrateEnvelope(envelope.project);
							} else {
								nativeProjectionTransactions.request(projectionGeneration);
							}
						},
					}),
				)
					.then((outcome): boolean | null => {
						if (outcome.status === "offShell") return null;
						if (outcome.status === "applied") {
							if (projectionGeneration === getProjectSwitchGeneration()) syncCommittedClipAudio(frozenCommand);
							nativeProjectionTransactions.recordReceipt(transaction, outcome.receipt.transaction, outcome.fence.revision, true);
							if (isNativeShell()) {
								pvLog(`dispatch ${command.type} native=applied rev=${outcome.fence.revision}`);
							}
							return true;
						}
						if (outcome.status === "noop") {
							nativeProjectionTransactions.recordReceipt(transaction, outcome.receipt.transaction, outcome.fence.revision, false);
							if (isRenderAffectingCommand(frozenCommand)) {
								const decline = new Error(
									`native declined ${command.type} (reducer returned noOp)`,
								);
								if (opts?.onNativeError) opts.onNativeError(decline);
								else deps.reportError(decline);
								deps.reconcileDecline?.(command.type, projectionGeneration);
							}
							return false;
						}
						// Rejected or unknown: report error and ensure mirror is resynced.
						const reason =
							outcome.status === "rejected"
								? outcome.reason
								: "uncertain dispatch outcome; resynchronized";
						const err = new Error(`native ${outcome.status} ${command.type}: ${reason}`);
						if (opts?.onNativeError) opts.onNativeError(err);
						else deps.reportError(err);
						if (!outcome.resynced && isRenderAffectingCommand(frozenCommand)) {
							deps.reconcileDecline?.(frozenCommand.type, projectionGeneration);
						}
						return outcome.status === "rejected" ? false : null;
					})
					.catch((error: unknown) => {
						if (opts?.onNativeError) opts.onNativeError(error);
						else deps.reportError(error);
						if (isRenderAffectingCommand(frozenCommand)) {
							deps.reconcileDecline?.(frozenCommand.type, projectionGeneration);
						}
						return null;
					}), transaction,
			);
		}

		return trackNativeDispatch(withMdsDispatchTrace(frozenCommand.type, () => deps.router.dispatch(frozenCommand)).then((result) => {
			// PREVIEW_FIX 3.1: a `false` is the reducer declining the command.
			// For render-affecting mutations that is a real divergence (the UI
			// shows the optimistic value while Rust kept the old one), so it
			// is reported through the same channel as a dispatch failure.
			// Harmless no-ops (same value, duplicate item on view commands)
			// stay quiet.
			if (result === false && isRenderAffectingCommand(frozenCommand)) {
				const decline = new Error(
					`native declined ${command.type} (reducer returned false)`,
				);
				if (isNativeShell()) {
					pvWarn(`dispatch ${command.type} DECLINED by Rust (reconciling from authoritative truth)`);
				}
				if (opts?.onNativeError) opts.onNativeError(decline);
				else deps.reportError(decline);
				// A decline publishes no project-changed event: reconcile the
				// optimistic mirror from authoritative truth and re-render.
				deps.reconcileDecline?.(command.type, projectionGeneration);
			} else if (isNativeShell()) {
				pvLog(`dispatch ${command.type} native=${result === null ? "n/a" : result ? "applied" : "declined-noop"}`);
			}
			if (result === true && projectionGeneration === getProjectSwitchGeneration()) syncCommittedClipAudio(frozenCommand);
			return result;
		}).catch((error: unknown) => {
			if (opts?.onNativeError) opts.onNativeError(error);
			else deps.reportError(error);
			// EA-03: a rejected native leg applied nothing in Rust — the
			// same divergence as a decline. Reconcile the optimistic mirror
			// from authoritative truth for render-affecting commands instead
			// of leaving the rejected edit on screen; harmless
			// transport/view commands stay quiet, matching the decline path.
			// `.then` and `.catch` are mutually exclusive per promise, so
			// reconciliation runs at most once per dispatch.
			if (isRenderAffectingCommand(frozenCommand)) {
						deps.reconcileDecline?.(frozenCommand.type, projectionGeneration);
			}
			return null;
		}), transaction);
	};
}

/**
 * Module-level dispatcher for non-React modules (AI tools, scene drop
 * handlers) that cannot call the `useEngineDispatch` hook. Bound once to
 * the `engineStore` singleton — the same local-first + native-mirror
 * contract as the hook path, so these call sites collapse onto the facade
 * instead of hand-rolling `engineStore.dispatch` + `mirrorCommandToNative`.
 */
export const dispatchEditorCommand = createEditorDispatcher((command, opts) =>
	engineStore.dispatch(command, opts),
);

/**
 * Dispatch SEVERAL commands that form ONE user intent.
 *
 * A gesture like "drop media on the monitor" is not one command: it creates a
 * lane and then the clip on it. Sending those as independent fire-and-forget
 * mirrors is not merely untidy — it is WRONG, for two reasons:
 *
 *   1. ORDERING. The native reducer declines `ADD_CLIP` whose track does not
 *      exist yet (`octavius-core/reducer.rs`: `let Some(t) = project.tracks
 *      .get_mut(&tid) else { return false }`). Two un-awaited IPC calls can
 *      arrive in either order, so the clip could be silently dropped — the UI
 *      would show it (optimistic local leg) while Rust never had it, which is
 *      exactly the "clip exists but the native preview is black" divergence.
 *   2. HISTORY. A drop is one gesture, so it must cost one undo entry, not N.
 *
 * So: every command is applied locally first, synchronously, in order (the UI
 * stays responsive and the web build is untouched); then, only inside the
 * shell, the SAME commands are replayed strictly sequentially inside ONE native
 * batch. On failure the batch is cancelled with `restore: true` (the native
 * store rolls back to the pre-gesture snapshot) and the failure is reported —
 * Lock 7's explicit degraded, never a silent half-applied state.
 *
 * Resolves `null` when there is no native leg (off-shell, or nothing routable).
 */
export function createEditorBatchDispatcher(
	dispatchLocal: LocalDispatch,
	deps: FacadeDeps = defaultDeps,
): (
	commands: readonly EditorCommand[],
	opts?: FacadeDispatchOpts,
) => Promise<boolean | null> {
	return (commands, opts) => {
		if (commands.length === 0) return Promise.resolve(null);
		// Same switch barrier as the single-command path: none of the batch may
		// land in a store that is being replaced.
		if (isProjectSwitchInProgress()) return Promise.resolve(false);

		const localSkipHistory = deps.isAuthority() ? true : (opts?.skipHistory ?? false);
		const frozenCommands = commands.map(snapshotCommand);
		for (const command of frozenCommands) {
			dispatchLocal(command, { skipHistory: localSkipHistory });
		}

		// Same scope rule as the single-command path: a UI-only command has no
		// Rust representation and stops here (see `native-command-scope.ts`).
		const routable = frozenCommands.filter(isNativelyRoutable);
		if (routable.length === 0) return Promise.resolve(null);
		if (!deps.isShell()) return Promise.resolve(null);

		const transaction = nativeProjectionTransactions.begin(
			`batch:${routable.map(commandProjectionTarget).join("|")}`, getLastSeenNativeRevision(),
		);
		nativeProjectionTransactions.prepareCommit(transaction);
		return trackNativeDispatch(mirrorOrderedBatch(deps, routable, opts, getProjectSwitchGeneration()), transaction);
	};
}

/** Replay commands into the native store, in order, inside one undo batch. */
async function mirrorOrderedBatch(
	deps: FacadeDeps,
	commands: readonly EditorCommand[],
	opts?: FacadeDispatchOpts,
	generation?: number,
): Promise<boolean | null> {
	const { router } = deps;
	// `batch*` are absent only on injected test seams, where sequential
	// dispatch is the honest degradation (order is still preserved).
	const begin = router.batchBegin?.bind(router);
	const end = router.batchEnd?.bind(router);
	const cancel = router.batchCancel?.bind(router);

	if (router.batchCommands) {
		try {
			const applied = await router.batchCommands(commands);
			if (applied === true && generation === getProjectSwitchGeneration()) commands.forEach(syncCommittedClipAudio);
			if (applied !== true) {
				deps.reconcileDecline?.(commands[0]?.type ?? "command", generation);
			}
			return applied;
		} catch (error) {
			if (opts?.onNativeError) opts.onNativeError(error);
			else deps.reportError(error);
			// EA-03: the driver already rolled the native batch back; the
			// local legs applied optimistically, so reconcile the mirror —
			// once, here in the catch (the success path never reconciles).
			deps.reconcileDecline?.(
				(commands[0] as { type?: unknown })?.type as string ?? "command",
				generation,
			);
			return null;
		}
	}

	let currentType: string =
		(commands[0] as { type?: unknown })?.type as string ?? "command";

	try {
		await begin?.();
		let last: boolean | null = null;
		for (const command of commands) {
			currentType =
				(command as { type?: unknown }).type as string ?? currentType;
			const applied = await withMdsDispatchTrace(currentType, () => router.dispatch(command));
			// A decline is NOT a transport failure (no throw), but it is still
			// a divergence: the local leg applied while Rust refused (e.g. an
			// ADD_CLIP whose lane never landed). Resolving `false` silently
			// into `void` callers is exactly how "clip shows, native preview
			// is black" stays invisible — so a decline is reported loudly
			// (Lock 7), through the same channel as a dispatch failure.
			if (applied === false) {
				const decline = new Error(
					`native declined ${(command as { type?: unknown }).type ?? "command"} (reducer returned false)`,
				);
				try {
					await cancel?.(true);
				} catch (rollbackError) {
					void rollbackError;
				}
				if (opts?.onNativeError) opts.onNativeError(decline);
				else deps.reportError(decline);
				// The native rollback restores Rust truth, but the local legs
				// above already applied: reconcile the mirror the same way
				// the single-command path does.
				deps.reconcileDecline?.(
					(command as { type?: unknown }).type as string ?? "command",
					generation,
				);
				return null;
			}
			last = applied;
		}
		await end?.();
		if (last === true && generation === getProjectSwitchGeneration()) commands.forEach(syncCommittedClipAudio);
		return last;
	} catch (error) {
		try {
			await cancel?.(true);
		} catch {
			// The report below is the contract; a failed rollback must not
			// swallow the original failure.
		}
		if (opts?.onNativeError) opts.onNativeError(error);
		else deps.reportError(error);
		// EA-03: native state rolled back (or never landed) while every
		// local leg above already applied — reconcile the mirror once.
		// The decline path returns earlier and never reaches this catch.
		deps.reconcileDecline?.(currentType, generation);
		return null;
	}
}

/** Module-level batch dispatcher over the `engineStore` singleton. */
export const dispatchEditorCommands = createEditorBatchDispatcher((command, opts) =>
	engineStore.dispatch(command, opts),
);

/** Native-authority content only. No optimistic local commands or local history. */
export type OwnedBatchResult =
  | { status: "committed"; receipt: TransactionReceipt }
  | { status: "notCommitted"; receipt?: TransactionReceipt }
  | { status: "notSubmitted"; reason: string }
  | { status: "unknown"; transactionId: string };

export async function submitOwnedNativeBatch(
  commands: readonly EditorCommand[], fence: RevisionFence,
): Promise<OwnedBatchResult> {
  if (!isNativeAuthority() || isProjectSwitchInProgress() || !nativeContentRouter.batchCommands ||
      !commands.length || commands.some(c => !isNativelyRoutable(c) || isBlockedDuringPreview(c.type))) {
    return { status: "notSubmitted", reason: "Native batch unavailable or blocked." };
  }
  const transactionId = crypto.randomUUID();
  const projectGeneration = getProjectSwitchGeneration();
  const box: { receipt?: TransactionReceipt } = {};
  try {
    await nativeContentRouter.batchCommands(commands, {
      transactionId, expectedFence: { ...fence }, onReceipt: r => { box.receipt = r; },
    });
  } catch (error) {
    if (error instanceof NativeBatchNotCommitted) return { status: "notCommitted" };
    return { status: "unknown", transactionId };
  }
  const r = box.receipt;
  if (!r || r.transaction !== transactionId || r.base.epoch !== fence.epoch ||
      r.base.revision !== fence.revision) return { status: "unknown", transactionId };
  if (r.outcome === "committed" && r.result) {
    if (projectGeneration === getProjectSwitchGeneration()) commands.forEach(syncCommittedClipAudio);
    return { status: "committed", receipt: r };
  }
  if (r.outcome === "noOp" || (typeof r.outcome === "object" && "rejected" in r.outcome))
    return { status: "notCommitted", receipt: r };
  return { status: "unknown", transactionId };
}

// The comparison deliberately includes all clip data and the collections used
// to resolve media, links, transitions, keyframes and ripple targets.
const editKeys = ["id", "rootSequenceId", "sequences", "clips", "tracks",
  "transitions", "keyframesByClip", "keyframes", "assets", "effects",
  "uploads", "mediaAssets"] as const;

export function stableEditJson(value: unknown): string {
  return JSON.stringify(value, (_key, v: unknown) =>
    v && typeof v === "object" && !Array.isArray(v)
      ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => a.localeCompare(b)))
      : v) ?? "undefined";
}
function editSignature(project: Record<string, unknown> | Project): string {
  const p = project as unknown as Record<string, unknown>;
  return stableEditJson(editKeys.map(k => [k, p[k]]));
}
export interface OwnedEditSnapshot {
  project: Project;
  localState: Project;
  signature: string;
  generation: number;
  fence: RevisionFence | null;
}
export function isOwnedEditCurrent(owner: OwnedEditSnapshot): boolean {
  return !isProjectSwitchInProgress() && !engineStore.isBatchOpen() &&
    owner.generation === getProjectSwitchGeneration() &&
    owner.signature === editSignature(engineStore.getState());
}
export async function captureOwnedEditSnapshot(): Promise<OwnedEditSnapshot | null> {
  if (isProjectSwitchInProgress() || engineStore.isBatchOpen() ||
      (isNativeAuthority() && engineStore.canRecordHistory())) return null;
  const local = engineStore.getState();
  const owner: OwnedEditSnapshot = {
    project: local, localState: local, signature: editSignature(local),
    generation: getProjectSwitchGeneration(), fence: null,
  };
  if (!isNativeAuthority()) return owner;
  const envelope = await nativeContentRouter.getProjectEnvelope?.();
  if (!envelope || !isOwnedEditCurrent(owner) ||
      editSignature(envelope.project) !== owner.signature) return null;
  owner.project = envelope.project as unknown as Project;
  owner.fence = { ...envelope.fence };
  return owner;
}

/** Apply canonical state only if no local update occurred since capture.
 * A later local edit must be resolved by the normal projection owner.
 */
export async function reconcileOwnedEdit(owner: OwnedEditSnapshot): Promise<void> {
  // Audition seeks may change only the playhead. Every other local field
  // must still match the captured state before a full projection is applied.
  const withoutPlayhead = (p: Project) => stableEditJson({ ...p, ui: { ...p.ui, playheadTime: 0 } });
  const original = withoutPlayhead(owner.localState);
  const current = () => !isProjectSwitchInProgress() && !engineStore.isBatchOpen() &&
    !engineStore.canRecordHistory() && getProjectSwitchGeneration() === owner.generation &&
    withoutPlayhead(engineStore.getState()) === original;
  if (!owner.fence || !current()) return;
  try {
    const envelope = await nativeContentRouter.getProjectEnvelope?.();
    if (!envelope || envelope.fence.epoch !== owner.fence.epoch || !current()) return;
    const { reconcileNativeProjection } = await import("./native-authority-hydrate");
    if (current()) {
      const project = envelope.project as unknown as Project;
      const playheadTime = engineStore.getState().ui.playheadTime;
      reconcileNativeProjection({ ...project, ui: { ...project.ui, playheadTime } }, current);
    }
  } catch (error) {
    console.error("[owned edit] canonical refresh failed", error);
  }
}
