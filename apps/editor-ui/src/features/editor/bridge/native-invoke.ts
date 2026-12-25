/**
 * bridge/native-invoke.ts
 *
 * Native command invocation with a hang-proof timeout bound.
 *
 * WHY A SEPARATE MODULE
 * ---------------------
 * `native-event-bridge.ts` is contractually push-only (criterion c of the
 * native preview/transport contracts): no `setTimeout`, `setInterval` or
 * `setImmediate` tokens may appear in that file. The invoke timeout below
 * genuinely needs a timer, so it lives here instead — the event bridge stays
 * a pure push adapter and the timeout logic stays unit-testable on its own.
 *
 * WHY A TIMEOUT AT ALL
 * --------------------
 * Tauri's own `core.js` logs "[TAURI] Couldn't find callback id ..." when the
 * frontend reloads while Rust is running an async operation: the JS callback
 * id is dead, so the `invoke()` promise NEVER settles — neither resolves nor
 * rejects. Without a bound, every bare `await invokeNative(...)` hangs
 * forever (busy spinner, no error bar, agent run stalled). The timeout turns
 * that silent hang into a rejection the existing catch paths already handle.
 */

/**
 * Read the injected `window.__TAURI_INTERNALS__`, or `null` when not running
 * in the native shell. Checked capability-by-capability so a partial or stale
 * injection degrades to "no native shell" instead of throwing mid-playback.
 */
interface TauriInvokeInternals {
	invoke<T>(cmd: string, payload?: unknown): Promise<T>;
}

// MDS: IPC span timing. The MDS client does not import this module, so this
// is a one-way dependency (no cycle) and a cheap no-op when no session runs.
import { mdsTrackIpc } from "./mds-client";

function perfStartNs(): number {
	if (typeof performance !== "undefined" && typeof performance.now === "function") {
		return Math.round(performance.now() * 1_000_000);
	}
	return Date.now() * 1_000_000;
}

function getInvokeInternals(): TauriInvokeInternals | null {
	if (typeof window === "undefined") return null;
	const internals = (
		window as unknown as { __TAURI_INTERNALS__?: Partial<TauriInvokeInternals> }
	).__TAURI_INTERNALS__;
	if (!internals) return null;
	if (typeof internals.invoke !== "function") return null;
	return internals as TauriInvokeInternals;
}

/** Default bound for a native command round-trip. */
export const DEFAULT_INVOKE_TIMEOUT_MS = 60_000;

/** Per-call options for {@link invokeNative}. */
export interface NativeInvokeOptions {
	/**
	 * Bound for this command in milliseconds. Defaults to
	 * {@link DEFAULT_INVOKE_TIMEOUT_MS}. Non-positive disables the bound
	 * (for commands that legitimately outlive it — prefer events for those).
	 */
	timeoutMs?: number;
}

/**
 * Invoke a native command.
 *
 * Returns `null` when not running in the native shell, so callers can no-op
 * instead of branching on the platform themselves. The promise rejects if the
 * Rust side returns an error — callers must decide whether that is fatal or
 * recoverable (I.3: never silently pretend it succeeded).
 *
 * The promise ALSO rejects on timeout, so a callback dropped by a reload can
 * never wedge the caller forever.
 */
export function invokeNative<T>(
	command: string,
	args?: Record<string, unknown>,
	options: NativeInvokeOptions = {},
): Promise<T> | null {
	const internals = getInvokeInternals();
	if (!internals) return null;
	const timeoutMs = options.timeoutMs ?? DEFAULT_INVOKE_TIMEOUT_MS;
	const mdsStartNs = perfStartNs();
	const pending = internals.invoke<T>(command, args);
	mdsTrackIpc(command, args, mdsStartNs, pending);
	if (!(timeoutMs > 0)) return pending;
	let timer: ReturnType<typeof setTimeout> | undefined;
	const bound = new Promise<T>((_, reject) => {
		timer = setTimeout(() => {
			reject(
				new Error(
					`Native command "${command}" timed out after ${timeoutMs}ms ` +
						`(the shell may have reloaded mid-call).`,
				),
			);
		}, timeoutMs);
	});
	return Promise.race([pending, bound]).finally(() => {
		if (timer !== undefined) clearTimeout(timer);
	});
}
