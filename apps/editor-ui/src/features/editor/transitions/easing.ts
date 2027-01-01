/**
 * transitions/easing.ts - THE canonical transition easing contract.
 *
 * Used by `the transition preview` (the project model the engine and
 * the export snapshot both rely on).
 *
 * The Rust evaluator (`ner-evaluation/src/transition_eval.rs::apply_easing`)
 * is the native authority and uses the polynomial set below. This module is
 * the TypeScript mirror of it, and the two are pinned to the same golden
 * vectors in the test suite (`tests/transition-easing-parity.test.ts`).
 *
 * These are the TRANSITION progress easings. Keyframe *segment* easing is a
 * different contract (cubic-bezier) and lives in the easing catalog.
 */

/** The easings a transition may use. */
export type TransitionEasing =
	| "linear"
	| "ease-in"
	| "ease-out"
	| "ease-in-out"
	| "ease-in-out-cubic"
	| "spring";

/** Every easing the contract defines, in the order the UI offers them. */
export const TRANSITION_EASINGS: readonly TransitionEasing[] = [
	"linear",
	"ease-in",
	"ease-out",
	"ease-in-out",
	"ease-in-out-cubic",
	"spring",
];

/** Is `value` an easing this contract defines? */
export function isTransitionEasing(value: unknown): value is TransitionEasing {
	return (
		typeof value === "string" &&
		(TRANSITION_EASINGS as readonly string[]).includes(value)
	);
}

/**
 * Apply a transition easing to a normalised progress value.
 *
 * @param t - Progress in [0, 1]. Values outside the range are clamped.
 * @param easing - The easing name. An unknown or absent easing falls through
 *   UNCHANGED (linear), matching the Rust evaluator — an unknown easing is
 *   never silently turned into a different curve.
 *
 * The canonical formulae (t ∈ [0, 1]):
 *   - linear            → t
 *   - ease-in           → t²
 *   - ease-out          → 1 − (1 − t)²
 *   - ease-in-out       → 3t² − 2t³   (smoothstep)
 *   - ease-in-out-cubic → 4t³ for t < 0.5, else 1 − (−2t + 2)³ / 2
 *   - spring            → 1 − cos(2.5πt) · e^(−4t)
 */
export function applyTransitionEasing(
	t: number,
	easing: string | undefined | null,
): number {
	if (!Number.isFinite(t)) return 0;
	const raw = Math.min(1, Math.max(0, t));
	switch (easing) {
		case "ease-in":
			return raw * raw;
		case "ease-out":
			return 1 - (1 - raw) * (1 - raw);
		case "ease-in-out":
			return 3 * raw * raw - 2 * raw * raw * raw;
		case "ease-in-out-cubic":
			return raw < 0.5
				? 4 * raw * raw * raw
				: 1 - (-2 * raw + 2) ** 3 / 2;
		case "spring":
			return 1 - Math.cos(raw * Math.PI * 2.5) * Math.exp(-raw * 4);
		default:
			return raw;
	}
}
