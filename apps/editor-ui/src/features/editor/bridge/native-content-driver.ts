/**
 * Routes content commands to the native editor and reconciles native receipts.
 * The UI applies presentation state locally. Content mutations require the native
 * shell and are projected back from Rust after a successful transaction.
 */
import { invokeNative } from "./native-event-bridge";
import { currentMdsDispatchTrace } from "./mds-client";
import { stage5Telemetry } from "./stage5-telemetry";
import { isNativeUiOnly } from "./native-command-scope";
import { isProjectSwitchInProgress } from "./project-switch";
import type { EditorCommand } from "../engine/engine-core";
import { isBlockedDuringPreview } from "../preview-mode";
import {
	CommandMailbox,
	type CommandMailboxStats,
	type CommandPriority,
} from "./command-mailbox";

/** The injectable IPC entry point, so the router is testable without Tauri. */
export type NativeInvoke = <T>(
	command: string,
	args?: Record<string, unknown>,
) => Promise<T> | null;

export interface RevisionFence {
	epoch: string;
	revision: number;
}

export interface ProjectEnvelope {
	fence: RevisionFence;
	project: Record<string, unknown>;
}

export type ReceiptOutcome =
	| "committed"
	| "noOp"
	| { rejected: { reason: string } }
	| "expired";

export type EntityKind = "clip" | "track" | "effect" | "keyframe";

export interface IdMapping {
	temporaryId: string;
	authoritativeId: string;
	entityKind: EntityKind;
}

export interface TransactionReceipt {
	transaction: string;
	commandTag: string;
	payloadDigest: number;
	base: RevisionFence;
	result: RevisionFence | null;
	outcome: ReceiptOutcome;
	idMappings?: IdMapping[];
}

export function replaceEntityIdsEverywhere<T extends Record<string, unknown>>(
	project: T,
	mappings: ReadonlyMap<string, string>,
): T {
	if (mappings.size === 0) return project;
	const mapId = (id: string): string => mappings.get(id) ?? id;
	const out = { ...project } as Record<string, unknown>;

	if (out.clips && typeof out.clips === "object") {
		const nextClips: Record<string, unknown> = {};
		for (const [k, rawClip] of Object.entries(out.clips as Record<string, Record<string, unknown>>)) {
			const nextId = mapId(k);
			const nextClip: Record<string, unknown> = { ...rawClip, id: nextId };
			if (typeof nextClip.linkGroupId === "string") {
				nextClip.linkGroupId = mapId(nextClip.linkGroupId);
			}
			nextClips[nextId] = nextClip;
		}
		out.clips = nextClips;
	}
	if (out.tracks && typeof out.tracks === "object") {
		const nextTracks: Record<string, unknown> = {};
		for (const [k, rawTrack] of Object.entries(out.tracks as Record<string, Record<string, unknown>>)) {
			const nextTrackId = mapId(k);
			const clipIds = Array.isArray(rawTrack.clipIds)
				? (rawTrack.clipIds as string[]).map(mapId)
				: rawTrack.clipIds;
			nextTracks[nextTrackId] = { ...rawTrack, id: nextTrackId, clipIds };
		}
		out.tracks = nextTracks;
	}
	if (out.ui && typeof out.ui === "object") {
		const ui = out.ui as Record<string, unknown>;
		if (Array.isArray(ui.selection)) {
			out.ui = { ...ui, selection: (ui.selection as string[]).map(mapId) };
		}
	}
	if (out.keyframesByClip && typeof out.keyframesByClip === "object") {
		const nextKf: Record<string, unknown> = {};
		for (const [k, v] of Object.entries(out.keyframesByClip as Record<string, unknown>)) {
			nextKf[mapId(k)] = v;
		}
		out.keyframesByClip = nextKf;
	}
	if (out.transitions && typeof out.transitions === "object") {
		const nextTr: Record<string, unknown> = {};
		for (const [k, rawTr] of Object.entries(out.transitions as Record<string, Record<string, unknown>>)) {
			nextTr[k] = {
				...rawTr,
				outgoingClipId: typeof rawTr.outgoingClipId === "string" ? mapId(rawTr.outgoingClipId) : rawTr.outgoingClipId,
				incomingClipId: typeof rawTr.incomingClipId === "string" ? mapId(rawTr.incomingClipId) : rawTr.incomingClipId,
			};
		}
		out.transitions = nextTr;
	}
	return out as T;
}

export function reconcileReceipt<T extends Record<string, unknown>>(
	receipt: TransactionReceipt,
	project: T,
): T {
	if (!receipt.idMappings || receipt.idMappings.length === 0) return project;
	const mappings = new Map(
		receipt.idMappings.map(({ temporaryId, authoritativeId }) => [temporaryId, authoritativeId]),
	);
	return replaceEntityIdsEverywhere(project, mappings);
}

export interface FencedDispatchResponse {
	applied: boolean;
	fence: RevisionFence;
	receipt: TransactionReceipt;
	changed: string[];
}

export type ReceiptLookup =
	| { found: TransactionReceipt }
	| "unknown"
	| { idReused: { existingDigest: number } };

/** A transport response is not proof of this command's outcome unless its
 * receipt belongs to the exact request. Project lifecycle commands may
 * legitimately produce a result in a new epoch.
 */
function matchesCommandReceipt(
	receipt: TransactionReceipt | null | undefined,
	transactionId: string,
	base: RevisionFence,
	commandTag: string,
): receipt is TransactionReceipt {
	return Boolean(
		receipt &&
		receipt.transaction === transactionId &&
		receipt.commandTag === commandTag &&
		receipt.base?.epoch === base.epoch &&
		receipt.base?.revision === base.revision &&
		receipt.result &&
		typeof receipt.result.epoch === "string" &&
		Number.isSafeInteger(receipt.result.revision) &&
		(receipt.outcome === "committed" || receipt.outcome === "noOp" ||
			(typeof receipt.outcome === "object" && receipt.outcome !== null &&
				typeof receipt.outcome.rejected?.reason === "string"))
	);
}

/** A structured native precondition rejection, before batch execution. */
export class NativeBatchNotCommitted extends Error {}

function isBatchPreconditionRejection(error: unknown): boolean {
  if (!error || typeof error !== "object" || !("code" in error) || !("message" in error)) return false;
  const e = error as { code: unknown; message: unknown };
  return typeof e.message === "string" &&
    (e.code === "stateDiverged" || e.code === "batchInProgress" || e.code === "invalidInput");
}

export type FencedDispatchOutcome =
	| { status: "applied"; fence: RevisionFence; receipt: TransactionReceipt }
	| { status: "noop"; fence: RevisionFence; receipt: TransactionReceipt }
	| { status: "rejected"; reason: string; resynced: boolean }
	| { status: "unknown"; resynced: boolean }
	| { status: "offShell" };

/**
 * Routes content mutations to the native store.
 *
 * Resolves to `null` when not running in the native shell, which is the
 * caller's signal to leave the web-only path in charge.
 */
export interface NativeContentRouter {
	/**
	 * Send one editor command to the native store.
	 *
	 * Resolves to `true` when the native reducer applied it, `false` when the
	 * reducer rejected it as a no-op (e.g. removing a transition that does not
	 * exist), and `null` when there is no native shell.
	 */
	dispatch(command: EditorCommand): Promise<boolean | null>;
	/**
	 * Fenced, idempotent command dispatch enforcing `RevisionFence` and
	 * `TransactionReceipt` semantics at the authoritative Rust boundary.
	 */
	dispatchFenced?(
		command: EditorCommand,
		opts?: {
			transactionId?: string;
			onResync?: (envelope: ProjectEnvelope) => void;
		},
	): Promise<FencedDispatchOutcome>;
	getProjectEnvelope?(): Promise<ProjectEnvelope | null>;
	getProjectFence?(): Promise<RevisionFence | null>;
	transactionStatus?(transactionId: string): Promise<ReceiptLookup | null>;
	/**
	 * Open a native undo batch: dispatches until `batchEnd` collapse into ONE
	 * history entry (mirrors TS beginBatch). Resolves `null` off-shell.
	 */
	batchCommands?(commands: readonly EditorCommand[], options?: {
		transactionId: string;
		scopeId?: string;
		expectedFence?: RevisionFence;
		onReceipt?: (receipt: TransactionReceipt) => void;
	}): Promise<boolean | null>;
	beginEditScope(): Promise<string | null>;
	finishEditScope(scopeId: string, commit: boolean): Promise<RevisionFence | null>;
	batchBegin(): Promise<null>;
	/**
	 * Close a native undo batch. Safe without a matching begin (the Rust side
	 * guards depth 0). Resolves `null` off-shell.
	 */
	batchEnd(): Promise<RevisionFence | null>;
	/**
	 * Abort a native undo batch. `restore=true` rolls the native project back
	 * to the pre-batch snapshot. Resolves `null` off-shell.
	 */
	batchCancel(restore: boolean): Promise<null>;
	/**
	 * Buffer clip ids in the native clipboard (Store-local, never history).
	 * Every TS `setClipboard` must pair with this so the buffers cannot
	 * diverge; the TS buffer stays as the synchronous local mirror.
	 * Resolves `null` off-shell.
	 */
	copyToClipboard(clipIds: string[]): Promise<boolean | null>;
	/**
	 * Native paste authority (plan V2 Phase 2 cutover): Rust performs the
	 * paste from its clipboard at the explicit `playheadMs` and mints the
	 * authoritative ids; the caller hydrates via `octavius_get_project` +
	 * local `LOAD_PROJECT` instead of constructing clips. Resolves `false`
	 * on decline (empty native clipboard — a no-op, not an error) and
	 * `null` off-shell (web keeps the local construction path).
	 */
	pasteFromClipboard(playheadMs: number): Promise<boolean | null>;
	/**
	 * Per-key keyframe mirrors (plan V2 Phase 5). Args are camelCase for the
	 * Rust snake_case params (clip_id→clipId, time_ms→timeMs,
	 * keyframe_id→keyframeId). Optional fields send explicit nulls so the
	 * wire shape is stable. Resolve `null` off-shell.
	 */
	keyframeAdd(args: {
		clipId: string;
		property: string;
		timeMs: number;
		value: unknown;
		interpolation?: string | null;
		keyframeId?: string | null;
	}): Promise<boolean | null>;
	keyframeUpdate(args: {
		clipId: string;
		property: string;
		keyframeId: string;
		value?: unknown;
		interpolation?: string | null;
	}): Promise<boolean | null>;
	keyframeRemove(args: { clipId: string; property: string; keyframeId: string }): Promise<
		boolean | null
	>;
	keyframeMove(args: {
		clipId: string;
		property: string;
		keyframeId: string;
		timeMs: number;
	}): Promise<boolean | null>;
	/**
	 * Per-mask mirrors. `effectId` selects the per-effect bag, null selects
	 * the clip bag (matches Rust Option<String>). Resolve `null` off-shell.
	 */
	maskAdd(args: { clipId: string; mask: unknown; effectId?: string | null }): Promise<
		boolean | null
	>;
	maskUpdate(args: {
		clipId: string;
		maskId: string;
		mask: unknown;
		effectId?: string | null;
	}): Promise<boolean | null>;
	maskRemove(args: { clipId: string; maskId: string; effectId?: string | null }): Promise<
		boolean | null
	>;
	getMailboxStats?: () => CommandMailboxStats;
	resetForProjectSwitch?: () => number;
	/**
	 * Run `operation` behind every command already enqueued on the shared
	 * mailbox (TL-D14 / B1). The discrete queue is strictly FIFO and a critical
	 * entry raises the barrier epoch (earlier interactive slots flush first),
	 * so when `operation` starts, every command dispatched before this call
	 * has settled (applied or rejected). Persistence (Save) must use this
	 * instead of `invokeNative` directly, or it can serialize a store that is
	 * still missing the newest edits.
	 *
	 * Rejects with `MailboxSaturatedError` when the critical queue is full;
	 * callers must surface that as a Save failure, never a silent success.
	 */
	enqueuePersistence<T>(operation: () => Promise<T> | null): Promise<T | null>;
}

function classifyEditorCommand(command: EditorCommand): {
	priority: CommandPriority;
	coalesceKey?: string;
	dependencyScope?: string;
} {
	const cmd = command as unknown as {
		type?: string;
		payload?: Record<string, unknown>;
	};
	const type = cmd.type ?? "";
	const payload = cmd.payload ?? {};
	const clipId =
		typeof payload.clipId === "string" && payload.clipId.length > 0
			? payload.clipId
			: undefined;
	switch (type) {
		case "UNDO":
		case "REDO":
		case "BEGIN_BATCH":
		case "END_BATCH":
		case "CANCEL_BATCH":
			return { priority: "critical" };
		case "SET_KEYFRAME_TRACK":
			return {
				priority: "interactive",
				coalesceKey: `SET_KEYFRAME_TRACK:${String(payload.clipId ?? "")}:${String(payload.property ?? "")}`,
				dependencyScope: clipId,
			};
		case "SET_KEYFRAME_TRACKS":
			return {
				priority: "interactive",
				coalesceKey: `SET_KEYFRAME_TRACKS:${String(payload.clipId ?? "")}`,
				dependencyScope: clipId,
			};
		case "UPDATE_CLIP_EFFECT":
		case "SET_EFFECT_PARAM":
			return {
				priority: "interactive",
				coalesceKey: `${type}:${String(payload.clipId ?? "")}:${String(payload.effectId ?? "")}:${String(payload.paramKey ?? payload.key ?? "")}`,
				dependencyScope: clipId,
			};
		case "SET_CLIP_OPACITY":
		case "SET_CLIP_TRANSFORM":
		case "SET_CLIP_VOLUME":
		case "SET_CLIP_PAN":
			return {
				priority: "interactive",
				coalesceKey: `${type}:${String(payload.clipId ?? "")}`,
				dependencyScope: clipId,
			};
		default:
			return { priority: "normal", dependencyScope: clipId };
	}
}

/**
 * Build the router over an injectable `invoke`.
 *
 * The command string is a **literal** on purpose: the bridge-wiring gate scans
 * source text for `invoke("<command>")`, so routing it through a constants map
 * would make the tripwire blind to this surface.
 */
/**
 * D16: the IPC payload is serialized when the mailbox drains, not when the
 * command is dispatched. The command object is captured by reference, so a
 * caller that mutates a payload after dispatching would change what Rust
 * receives while the local reducer already applied the original. Snapshot at
 * dispatch time. Commands are plain JSON data by contract; an exotic payload
 * that cannot be cloned keeps the old reference instead of failing the edit.
 */
function snapshotArgs<T extends Record<string, unknown>>(args: T): T {
	try {
		return structuredClone(args);
	} catch {
		return args;
	}
}

function snapshotCommand(command: EditorCommand): EditorCommand {
	try {
		return structuredClone(command) as EditorCommand;
	} catch {
		return command;
	}
}

export function createNativeContentRouter(invokeNative: NativeInvoke): NativeContentRouter {
	const mailbox = new CommandMailbox();
	let confirmedFence: RevisionFence | null = null;
	const invoke = <T>(
		command: string,
		args?: Record<string, unknown>,
		options?: {
			priority?: CommandPriority;
			coalesceKey?: string;
			dependencyScope?: string;
			allowReservedCriticalSlot?: boolean;
		},
	) => {
		const enqueuedAt = performance.now();
		let startedAt = enqueuedAt;
		const record = (failed: boolean) => {
			const completedAt = performance.now();
			stage5Telemetry.recordCommandLatency({
				command,
				priority: String(options?.priority ?? "normal"),
				queued_ms: startedAt - enqueuedAt,
				execution_ms: completedAt - startedAt,
				total_ms: completedAt - enqueuedAt,
				at_ms: completedAt,
			});
			if (failed) return;
		};
		return mailbox.enqueue<T>(() => {
			startedAt = performance.now();
			const pending = invokeNative<T>(command, args) ?? null;
			if (pending && typeof pending.then === "function") {
				return pending.then(
					(value) => {
						record(false);
						return value;
					},
					(error: unknown) => {
						record(true);
						throw error;
					},
				);
			}
			record(false);
			return pending;
		}, options);
	};

	return {
		dispatch: (command) => {
			if (isNativeUiOnly(command)) return Promise.resolve(null);
			if (isBlockedDuringPreview(command.type)) return Promise.resolve(false);
			// Project-switch barrier (TL-D14 / B7.2): the store is being
			// replaced; a command built against the outgoing project must not
			// mutate the incoming one. Direct router callers (gesture code)
			// bypass the facade, so the refusal lives here too. `null` = no
			// native leg, the honest signal for a command that was not sent.
			if (isProjectSwitchInProgress()) return Promise.resolve(null);
			const classification = classifyEditorCommand(command);
			const mdsTrace = currentMdsDispatchTrace();
			const dispatchArgs: Record<string, unknown> = {
				command: command as unknown as Record<string, unknown>,
			};
			if (mdsTrace) {
				dispatchArgs.mdsTraceId = mdsTrace.traceId;
				dispatchArgs.mdsParentSpanId = mdsTrace.parentSpanId;
			}
			const pending = invoke<boolean>(
				"octavius_dispatch",
				snapshotArgs(dispatchArgs),
				classification,
			);
			return pending ?? Promise.resolve(null);
		},
		getProjectFence: () => {
			const pending = invokeNative<RevisionFence>("octavius_store_fence");
			return pending ?? Promise.resolve(null);
		},
		getProjectEnvelope: () => {
			const pending = invokeNative<ProjectEnvelope>("octavius_project_envelope");
			return pending ?? Promise.resolve(null);
		},
		transactionStatus: (transactionId) => {
			const pending = invokeNative<ReceiptLookup>("octavius_transaction_status", {
				transactionId,
			});
			return pending ?? Promise.resolve(null);
		},
		dispatchFenced: (command, opts) => {
			if (isNativeUiOnly(command)) return Promise.resolve({ status: "offShell" });
			if (isBlockedDuringPreview(command.type)) {
				return Promise.resolve({
					status: "rejected",
					reason: `editing is disabled during historical preview: ${command.type}`,
					resynced: false,
				});
			}
			if (isProjectSwitchInProgress()) {
				return Promise.resolve({
					status: "rejected",
					reason: "project switch in progress",
					resynced: false,
				});
			}
			const transactionId = opts?.transactionId ?? crypto.randomUUID();
			const classification = classifyEditorCommand(command);
			const mdsTrace = currentMdsDispatchTrace();
			const resyncEnvelope = async (): Promise<ProjectEnvelope | null> => {
				confirmedFence = null;
				const envPending = invokeNative<ProjectEnvelope>("octavius_project_envelope");
				if (!envPending) return null;
				const env = await envPending;
				if (!env) return null;
				confirmedFence = env.fence;
				opts?.onResync?.(env);
				return env;
			};
			return (mailbox.enqueue<FencedDispatchOutcome>(async () => {
				if (!confirmedFence) {
					const envPending = invokeNative<ProjectEnvelope>("octavius_project_envelope");
					if (!envPending) return { status: "offShell" };
					const env = await envPending;
					if (!env) return { status: "offShell" };
					confirmedFence = env.fence;
				}
				const base = confirmedFence;
				const payload: Record<string, unknown> = {
					transactionId,
					expectedFence: base as unknown as Record<string, unknown>,
					command: command as unknown as Record<string, unknown>,
				};
				if (mdsTrace) {
					payload.mdsTraceId = mdsTrace.traceId;
					payload.mdsParentSpanId = mdsTrace.parentSpanId;
				}
				const fencedPayload = snapshotArgs(payload);
				try {
					const pending = invokeNative<FencedDispatchResponse>(
						"octavius_dispatch_fenced",
						fencedPayload,
					);
					if (!pending) return { status: "offShell" };
					const res = await pending;
					if (!matchesCommandReceipt(res.receipt, transactionId, base, command.type) ||
						res.applied !== (res.receipt.outcome === "committed") ||
						res.receipt.result?.epoch !== res.fence?.epoch ||
						res.receipt.result?.revision !== res.fence?.revision) {
						// Resolve through the original transaction ID below. Never
						// acknowledge a mismatched response or submit a new edit.
						throw new Error("Unmatched native command receipt");
					}
					confirmedFence = res.fence;
					if (typeof res.receipt.outcome === "object") {
						return { status: "rejected", reason: res.receipt.outcome.rejected.reason, resynced: false };
					}
					return {
						status: res.applied ? "applied" : "noop",
						fence: res.fence,
						receipt: res.receipt,
					};
				} catch (err: unknown) {
					const code =
						typeof err === "object" && err !== null && "code" in err
							? String((err as { code: unknown }).code)
							: "";
					if (code === "stateDiverged" || code === "idReused" || code === "batchPoisoned") {
						await resyncEnvelope();
						return {
							status: "rejected",
							reason: code,
							resynced: true,
						};
					}
					if (code === "invalidInput" || code === "approvalError" || code === "batchInProgress") {
						return {
							status: "rejected",
							reason: code,
							resynced: false,
						};
					}
					// Timeout or uncertain transport outcome: query receipt status
					// before deciding; on Unknown, resynchronize from canonical envelope.
					try {
						const statusPending = invokeNative<ReceiptLookup>("octavius_transaction_status", {
							transactionId,
						});
						if (statusPending) {
							const lookup = await statusPending;
							if (typeof lookup === "object" && lookup !== null && "found" in lookup) {
								const receipt = lookup.found;
								if (!matchesCommandReceipt(receipt, transactionId, base, command.type)) {
									await resyncEnvelope();
									return { status: "unknown", resynced: true };
								}
								if (receipt.result) confirmedFence = receipt.result;
								if (receipt.outcome === "committed") {
									return { status: "applied", fence: confirmedFence, receipt };
								}
								if (receipt.outcome === "noOp") {
									return { status: "noop", fence: confirmedFence, receipt };
								}
								if (typeof receipt.outcome === "object") {
									return { status: "rejected", reason: receipt.outcome.rejected.reason, resynced: false };
								}
							}
						}
					} catch {
						// Fall through to canonical resynchronization.
					}
					await resyncEnvelope();
					return { status: "unknown", resynced: true };
				}
			}, classification) ?? Promise.resolve(null)).then((v) => v ?? { status: "offShell" });
		},
		// Each command string below is a literal directly inside its invoke
		// call on purpose: verify/bridge-wiring-gate.mjs scans source text for
		// invoke("<command>"), and routing through a helper would blind it.
		batchCommands: (commands, options) => {
			if (isProjectSwitchInProgress()) return Promise.resolve(null);
			const expected = options?.expectedFence ? { ...options.expectedFence } : undefined;
			const eligible = commands.filter((command) =>
				!isNativeUiOnly(command) && !isBlockedDuringPreview(command.type));
			if (expected && eligible.length !== commands.length) return Promise.resolve(false);
			let routable: EditorCommand[];
			try {
				routable = expected ? structuredClone(eligible) : eligible.map(snapshotCommand);
			} catch {
				return Promise.reject(new NativeBatchNotCommitted("Batch payload could not be frozen."));
			}
			if (routable.length === 0) return Promise.resolve(null);
			const transactionId = options?.transactionId ?? crypto.randomUUID();
			return mailbox.enqueue(async () => {
				if (isProjectSwitchInProgress()) return null;
				if (!expected && !confirmedFence) {
					const env = await invokeNative<ProjectEnvelope>("octavius_project_envelope");
					if (!env) return null;
					confirmedFence = env.fence;
				}
				const base = expected ?? confirmedFence;
				if (!base) return null;
				let receipt: TransactionReceipt | undefined;
				let applied: boolean | null = null;
				try {
					const result = await invokeNative<FencedDispatchResponse>("octavius_dispatch_batch_fenced", {
						transactionId, expectedFence: base, commands: routable, scopeId: options?.scopeId,
					});
					if (!result) return null;
					confirmedFence = result.fence;
					receipt = result.receipt;
					applied = result.applied;
				} catch (error) {
					confirmedFence = null;
					if (isBatchPreconditionRejection(error))
						throw new NativeBatchNotCommitted("Native batch rejected before execution.");
					try {
						const lookup = await invokeNative<ReceiptLookup>("octavius_transaction_status", {
              transactionId, expectedFence: base, commands: routable,
            });
						if (lookup && typeof lookup === "object" && "found" in lookup) {
							receipt = lookup.found;
							applied = receipt.outcome === "committed";
						}
					} catch { /* outcome remains unknown */ }
					if (!receipt) throw error;
				}
				if (!matchesCommandReceipt(receipt, transactionId, base, "EDIT_GESTURE_BATCH") ||
					applied !== (receipt.outcome === "committed")) {
					confirmedFence = null;
					throw new Error("Unmatched batch receipt");
				}
				// Deliver once, outside the transport catch. A consumer exception cannot trigger a lookup or redelivery.
				try { options?.onReceipt?.(receipt); }
				catch (error) { console.error("[batch receipt callback]", error); }
				return applied;
			}, { priority: "critical" });
		},
		beginEditScope: () => invoke<string>("octavius_edit_scope_begin", undefined, { priority: "critical" }) ?? Promise.resolve(null),
		finishEditScope: (scopeId, commit) => {
			confirmedFence = null;
			return invoke<RevisionFence>("octavius_edit_scope_finish", { scopeId, commit }, { priority: "critical", allowReservedCriticalSlot: true }) ?? Promise.resolve(null);
		},
		batchBegin: () => {
			const pending = invoke<null>("octavius_batch_begin", undefined, {
				priority: "critical",
			});
			return pending ?? Promise.resolve(null);
		},
		batchEnd: () => {
			confirmedFence = null;
			const pending = invoke<RevisionFence>("octavius_batch_end", undefined, {
				priority: "critical",
				allowReservedCriticalSlot: true,
			});
			return pending ?? Promise.resolve(null);
		},
		batchCancel: (restore) => {
			confirmedFence = null;
			const pending = invoke<null>(
				"octavius_batch_cancel",
				{ restore },
				{ priority: "critical", allowReservedCriticalSlot: true },
			);
			return pending ?? Promise.resolve(null);
		},
		copyToClipboard: (clipIds) => {
			const pending = invoke<boolean>("octavius_clipboard_copy", { clipIds });
			return pending ?? Promise.resolve(null);
		},
		pasteFromClipboard: (playheadMs) => {
			const pending = invoke<boolean>("octavius_clipboard_paste", { playheadMs });
			return pending ?? Promise.resolve(null);
		},
		keyframeAdd: (args) => {
			const pending = invoke<boolean>("octavius_keyframe_add", {
				clipId: args.clipId,
				property: args.property,
				timeMs: args.timeMs,
				value: args.value as Record<string, unknown>,
				interpolation: args.interpolation ?? null,
				keyframeId: args.keyframeId ?? null,
			});
			return pending ?? Promise.resolve(null);
		},
		keyframeUpdate: (args) => {
			const pending = invoke<boolean>("octavius_keyframe_update", {
				clipId: args.clipId,
				property: args.property,
				keyframeId: args.keyframeId,
				value: (args.value ?? null) as Record<string, unknown>,
				interpolation: args.interpolation ?? null,
			});
			return pending ?? Promise.resolve(null);
		},
		keyframeRemove: (args) => {
			const pending = invoke<boolean>("octavius_keyframe_remove", {
				clipId: args.clipId,
				property: args.property,
				keyframeId: args.keyframeId,
			});
			return pending ?? Promise.resolve(null);
		},
		keyframeMove: (args) => {
			const pending = invoke<boolean>(
				"octavius_keyframe_move",
				{
					clipId: args.clipId,
					property: args.property,
					keyframeId: args.keyframeId,
					timeMs: args.timeMs,
				},
				{
					priority: "interactive",
					coalesceKey: `keyframeMove:${args.clipId}:${args.property}:${args.keyframeId}`,
					dependencyScope: args.clipId,
				},
			);
			return pending ?? Promise.resolve(null);
		},
		maskAdd: (args) => {
			const pending = invoke<boolean>("octavius_mask_add", {
				clipId: args.clipId,
				mask: args.mask as Record<string, unknown>,
				effectId: args.effectId ?? null,
			});
			return pending ?? Promise.resolve(null);
		},
		maskUpdate: (args) => {
			const pending = invoke<boolean>(
				"octavius_mask_update",
				{
					clipId: args.clipId,
					maskId: args.maskId,
					mask: args.mask as Record<string, unknown>,
					effectId: args.effectId ?? null,
				},
				{
					priority: "interactive",
					coalesceKey: `maskUpdate:${args.clipId}:${args.effectId ?? ""}:${args.maskId}`,
					dependencyScope: args.clipId,
				},
			);
			return pending ?? Promise.resolve(null);
		},
		maskRemove: (args) => {
			const pending = invoke<boolean>("octavius_mask_remove", {
				clipId: args.clipId,
				maskId: args.maskId,
				effectId: args.effectId ?? null,
			});
			return pending ?? Promise.resolve(null);
		},
		getMailboxStats: () => mailbox.getStats(),
		resetForProjectSwitch: () => {
			confirmedFence = null;
			return mailbox.advanceContextEpoch();
		},
		enqueuePersistence: (operation) =>
			mailbox.enqueue(operation, { priority: "critical" }),
	};
}

/** The router bound to the real IPC entry point. */
export const nativeContentRouter: NativeContentRouter =
	createNativeContentRouter(invokeNative);

/**
 * Fire-and-forget mirror of one editor command into the native store.
 *
 * Returns the pending promise so a caller that NEEDS to hydrate afterwards can
 * await it, but nothing is required to. Rejections are reported through
 * `onError` rather than swallowed: I.3 forbids pretending a native write
 * succeeded, and a silent failure here is precisely the divergence this module
 * exists to remove.
 *
 * Callers must pass the SAME object they gave their own reducer. Passing a
 * second, separately-built command would reintroduce the divergence.
 */
export function mirrorCommandToNative(
	command: EditorCommand,
	onError?: (error: unknown) => void,
): Promise<boolean | null> | null {
	const pending = nativeContentRouter.dispatch(command);
	if (!pending) return null;
	return pending.catch((error) => {
		if (onError) onError(error);
		else {
			// No handler supplied: surface it, do not hide it.
			console.error("[native-content-driver] native dispatch failed", error);
		}
		return null;
	});
}
