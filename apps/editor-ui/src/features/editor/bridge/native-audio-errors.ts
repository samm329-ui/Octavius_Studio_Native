/**
 * bridge/native-audio-errors.ts
 * ─────────────────────────────────────────────────────────────────────────────
 * The native audio engine is authoritative. When it cannot perform an
 * operation, the frontend must SURFACE that — never quietly fall back to
 * TypeScript DSP. These are the typed refusals.
 *
 * The Rust side prefixes its refusals with `unsupported:<code>:`, which
 * `fromNativeRejection` maps to the matching code. Anything else stays a plain
 * `Error` (a real failure, not a documented gap).
 */

/** Documented capability gaps of the native engine. */
export type NativeAudioUnsupportedCode =
	/** No native session exists (not in the shell, or none created yet). */
	| "no-session"
	/** A string/enum/boolean parameter cannot be updated without a rebuild. */
	| "non-numeric-param"
	/** The requested effect kind has no native implementation. */
	| "unsupported-effect"
	/** Time-stretch (WSOLA) has no native implementation yet. */
	| "time-stretch"
	/** Per-effect live telemetry (input/output meters) is not exposed natively. */
	| "live-telemetry"
	/** The tap IPC did not answer within the hard timeout. */
	| "tap-timeout";

export class NativeAudioUnsupportedError extends Error {
	readonly code: NativeAudioUnsupportedCode;

	constructor(code: NativeAudioUnsupportedCode, message: string) {
		super(message);
		this.name = "NativeAudioUnsupportedError";
		this.code = code;
	}
}

export function isNativeAudioUnsupported(
	error: unknown,
): error is NativeAudioUnsupportedError {
	return (
		error instanceof NativeAudioUnsupportedError ||
		(error as { name?: string } | null)?.name === "NativeAudioUnsupportedError"
	);
}

/**
 * Map a native rejection to a typed unsupported error.
 *
 * Rust emits `unsupported:<code>: <message>`; everything else is re-thrown
 * unchanged so genuine failures are never masked as "not supported".
 */
export function fromNativeRejection(error: unknown): unknown {
	if (error instanceof Error) {
		const match = /^unsupported:([a-z-]+):\s*(.*)$/s.exec(error.message);
		if (match) {
			return new NativeAudioUnsupportedError(
				match[1] as NativeAudioUnsupportedCode,
				match[2] || error.message,
			);
		}
	}
	return error;
}

/** Throw the typed refusal for a feature the native engine does not implement. */
export function unsupportedFeature(
	code: NativeAudioUnsupportedCode,
	feature: string,
): never {
	throw new NativeAudioUnsupportedError(
		code,
		`${feature} is not implemented by the native audio engine`,
	);
}
