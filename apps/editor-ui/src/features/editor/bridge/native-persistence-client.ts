/**
 * bridge/native-persistence-client.ts
 *
 * Native persistence surface (plan V2 Phase 8: File Save/Save As/Open on the
 * native project store).
 *
 * WHAT THIS IS
 * ------------
 * Injectable client over the EXISTING project endpoints
 * (`octavius_project_save/load`, `octavius_new_project`, `octavius_get_project`)
 * plus the dialog capability (`octavius_project_io_begin`, kind "save"|"open")
 * and the boot hydrate (`octavius_project_hydrate`).
 *
 * P0-7: the renderer never supplies a filesystem path. Rust opens the native
 * dialog and returns an opaque, single-use token; save/load present that token.
 *
 * AUTHORITY CONTRACT (B7.1, decided 2026-12-08; see document 18):
 *   Boot / session recovery   localStorage autosave (the only cross-launch
 *                             persistence; the native store does not survive
 *                             a restart)
 *   In-process mutations      Native store (every routable command mirrored)
 *   Explicit Open             Replaces BOTH TS and native project state
 *   Save to project file      Writes authoritative native state
 * They are layers, not competing sources of truth: boot seeds the native
 * store from the session because at boot no native project is open; Open
 * replaces both; Save reads the native store. TS-only edits not yet mirrored
 * are tracked migration debt (memory log), never silently merged; the save
 * path must not pretend otherwise.
 * - Save is ORDERED behind the native command mailbox (TL-D14 / B1): the
 *   mailbox is strict FIFO, so enqueuing the save as a critical entry
 *   guarantees every command dispatched before it has settled before Rust
 *   serializes the store. A save issued while a slow batch is in flight waits
 *   for it; a saturated mailbox surfaces as a Save error, never a success.
 * - Open hydrates the TS store LOCALLY via LOAD_PROJECT: the Rust reducer
 *   rejects LoadProject by design (full replace handled by the loader), so a
 *   facade round-trip would be a pointless IPC returning false.
 * - Boot hydrates the NATIVE store from the TS project
 *   (`octavius_project_hydrate`): the editor restores localStorage locally,
 *   and without this push the shell keeps an empty project after every
 *   reload while the UI shows clips - the native preview then renders black
 *   with zero skips (nothing to skip). Rejections propagate loudly (Lock 7).
 * - Autosave stays localStorage (recorded decision) until native
 *   autosave-to-file is explicitly enabled.
 *
 * CONVENTIONS: gate-visible literals, off-shell nulls, rejections propagate.
 */

import { invokeNative } from "./native-event-bridge";
import { isProjectSessionReady } from "./project-session-safety";
import { nativeProjectionTransactions } from "./native-projection-transactions";
import { nativeContentRouter } from "./native-content-driver";
import { defaultAudioParamSync } from "./audio-param-sync";

/** The injectable IPC entry point, so the client is testable without Tauri. */
export type NativeInvoke = <T>(
	command: string,
	args?: Record<string, unknown>,
) => Promise<T> | null;

/**
 * Orders persistence work behind already-enqueued commands (TL-D14 / B1).
 * The production client passes the native command mailbox; tests can pass a
 * direct runner to assert the IPC contract in isolation.
 */
export type PersistenceOrdering = <T>(
	operation: () => Promise<T> | null,
) => Promise<T | null>;

/** Unordered runner: the operation starts immediately (tests / web only). */
const directOrdering: PersistenceOrdering = (operation) => {
	const pending = operation();
	return pending ?? Promise.resolve(null);
};

/** `ProjectIo` wire shape. */
export interface NativeProjectIo {
	path: string;
	bytes: number;
}

/**
 * Opaque project JSON. Named (not inline `Record<string, unknown>`) so the
 * bridge-wiring gate's `invoke<T>(...)` regex — which cannot span nested
 * angle brackets — keeps seeing every command literal in this file.
 */
export type NativeProjectJson = Record<string, unknown>;

/**
 * One Batch-4 (D6/D10) load repair, produced by the Rust decode-time
 * normalization and carried back so the UI can surface it as a notice —
 * repairs are observable to the user, never merely logged. Mirrors
 * `octavius_format::LoadRepair`.
 */
export interface LoadRepair {
	sequenceId: string;
	field: string;
	original: string;
	repaired: string;
	reason: string;
}

/** `octavius_project_load` / `octavius_project_hydrate` wire envelope. */
export interface LoadedProjectEnvelope {
	project: NativeProjectJson;
	repairs: LoadRepair[];
}

/**
 * Unwrap the load envelope. Tolerates a bare project object (older shell
 * builds / test doubles) by treating it as `{ project, repairs: [] }`.
 */
function unwrapLoadedProject(result: unknown): LoadedProjectEnvelope | null {
	if (result === null || result === undefined) return null;
	const record = result as Record<string, unknown>;
	if (
		typeof record === "object" &&
		record.project !== null &&
		typeof record.project === "object"
	) {
		return {
			project: record.project as NativeProjectJson,
			repairs: Array.isArray(record.repairs) ? (record.repairs as LoadRepair[]) : [],
		};
	}
	return { project: record, repairs: [] };
}

/** Picker dialog kind. `saveCopy` picks a destination without retaining it
 * as the active project's working path (NAV-01). */
export type ProjectPickerKind = "save" | "open" | "saveCopy";

/** Opaque dialog capability. `display` is a UI label, never a path. */
export interface ProjectIoBegin {
	token: string;
	display: string;
}

/**
 * Routes persistence intents to the native engine.
 *
 * Pure with respect to app state — hydration and UI feedback are the
 * caller's job.
 */
export interface NativePersistenceClient {
	/** Native save/open dialog; null when cancelled or off-shell. Rust keeps
	 * the selected path and returns only a single-use token. */
	beginProjectIo(kind: ProjectPickerKind): Promise<ProjectIoBegin | null>;
	/** Persist the NATIVE store using a dialog-issued capability token. */
	saveProject(token: string): Promise<NativeProjectIo | null>;
	/** NAV-01: persist a copy to the dialog path WITHOUT retaining it as the
	 * current project path. Later ordinary saves still target the original. */
	saveCopyProject(token: string): Promise<NativeProjectIo | null>;
	/** Repeat-save to the path Rust retained; null when no file is open. */
	saveCurrentProject(): Promise<NativeProjectIo | null>;
	/** Load a dialog-selected file via its capability token. Returns the
	 * project plus the decode-time repair ledger (Batch 4 D6/D10). */
	loadProject(token: string): Promise<LoadedProjectEnvelope | null>;
	/** Reset to a fresh project in the native store; returns it for hydration. */
	newProject(name?: string): Promise<Record<string, unknown> | null>;
	/** Read the native project (verification / hydration source). */
	getProject(): Promise<Record<string, unknown> | null>;
	/**
	 * Push a TS-shaped project object into the native store (boot hydrate).
	 * Returns the project Rust actually stored, for confirmation. Rejects
	 * loudly on shape mismatch — silently keeping the old store while the UI
	 * shows another project is the defect this exists to remove.
	 */
	hydrateProject(project: NativeProjectJson): Promise<LoadedProjectEnvelope | null>;
}

/**
 * Build the client over an injectable `invoke`.
 *
 * Literals stay directly inside the invoke calls: the bridge-wiring gate
 * scans source text for `invoke("<command>")`.
 */
/**
 * Centralized project-switch / hydration fence: advances the native command
 * mailbox context epoch and resets audio parameter sync so stale queued
 * updates from a previous project or pre-undo/load state are cancelled.
 * `upload-store` and `agent-tasks` route through `nativeContentRouter` and
 * inherit this fence automatically.
 */
export function fenceProjectSwitch(): void {
	nativeContentRouter.resetForProjectSwitch?.();
	defaultAudioParamSync.reset();
}

export function createNativePersistenceClient(
	invoke: NativeInvoke,
	ordering: PersistenceOrdering = directOrdering,
): NativePersistenceClient {
	const settle = <T>(pending: Promise<T> | null): Promise<T | null> =>
		pending ?? Promise.resolve(null);
	const canSave = () => isProjectSessionReady() &&
		!["pending", "failed"].includes(nativeProjectionTransactions.getStatus().status);

	return {
		beginProjectIo: (kind: ProjectPickerKind) =>
			settle(invoke<ProjectIoBegin | null>("octavius_project_io_begin", { operation: kind })),

		saveProject: (token: string) =>
			ordering(() => canSave() ? invoke<NativeProjectIo>("octavius_project_save", { token }) : Promise.resolve(null)),

		saveCopyProject: (token: string) =>
			ordering(() => canSave() ? invoke<NativeProjectIo>("octavius_project_save_copy", { token }) : Promise.resolve(null)),

		saveCurrentProject: () =>
			ordering(() => canSave() ? invoke<NativeProjectIo | null>("octavius_project_save_current") : Promise.resolve(null)),

		loadProject: (token: string) => {
			fenceProjectSwitch();
			return ordering(() =>
				invoke<unknown>("octavius_project_load", { token }),
			).then(unwrapLoadedProject);
		},

		newProject: (name?: string) => {
			fenceProjectSwitch();
			return ordering(() =>
				invoke<NativeProjectJson>("octavius_new_project", { name: name ?? null }),
			);
		},

		getProject: () => settle(invoke<NativeProjectJson>("octavius_get_project")),

		hydrateProject: (project: NativeProjectJson) => {
			fenceProjectSwitch();
			return ordering(() =>
				invoke<unknown>("octavius_project_hydrate", { project }),
			).then(unwrapLoadedProject);
		},
	};
}

/** The client bound to the real IPC entry point. */
export const nativePersistenceClient: NativePersistenceClient =
	createNativePersistenceClient(invokeNative, (operation) =>
		nativeContentRouter.enqueuePersistence(operation),
	);
