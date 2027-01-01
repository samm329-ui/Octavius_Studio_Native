/**
 * Native undo/redo client. Callers refresh the UI projection after a
 * successful history operation.
 */
import { invokeNative } from "./native-event-bridge";

/** The injectable IPC entry point, so the client is testable without Tauri. */
export type NativeInvoke = <T>(
	command: string,
	args?: Record<string, unknown>,
) => Promise<T> | null;

/** `UndoRedoState` wire shape (Rust struct, serde field names verbatim). */
export interface NativeUndoRedoState {
	can_undo: boolean;
	can_redo: boolean;
}

/** The UI-facing history snapshot (camelCase; mapped from the wire shape). */
export interface HistoryAuthoritySnapshot {
	canUndo: boolean;
	canRedo: boolean;
}

/**
 * Routes history intents to the native engine.
 *
 * Pure with respect to app state â€” hydration and UI feedback are the
 * caller's job.
 */
export interface NativeHistoryClient {
	/** Undo one native gesture. `false` = empty stack (decline, not error). */
	undo(): Promise<boolean | null>;
	/** Redo one native gesture. `false` = empty stack (decline, not error). */
	redo(): Promise<boolean | null>;
	/** Current native undo/redo availability (drives button state). */
	undoRedoState(): Promise<HistoryAuthoritySnapshot | null>;
	/** Lock 3 revision counter (cheap drift probe for gesture boundaries). */
	storeRevision(): Promise<number | null>;
}

/**
 * Build the client over an injectable `invoke`.
 *
 * Literals stay directly inside the invoke calls: the bridge-wiring gate
 * scans source text for `invoke("<command>")`.
 */
export function createNativeHistoryClient(invoke: NativeInvoke): NativeHistoryClient {
	const settle = <T>(pending: Promise<T> | null): Promise<T | null> =>
		pending ?? Promise.resolve(null);

	return {
		undo: () => settle(invoke<boolean>("octavius_undo")),

		redo: () => settle(invoke<boolean>("octavius_redo")),

		undoRedoState: async () => {
			const state = await settle(
				invoke<NativeUndoRedoState>("octavius_undo_redo_state"),
			);
			if (!state) return null;
			return { canUndo: state.can_undo, canRedo: state.can_redo };
		},

		storeRevision: () => settle(invoke<number>("octavius_store_revision")),
	};
}

/** The client bound to the real IPC entry point. */
export const nativeHistoryClient: NativeHistoryClient =
	createNativeHistoryClient(invokeNative);
