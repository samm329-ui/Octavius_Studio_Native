/**
 * bezier-core — cubic-bezier solving, straight from the compiled Rust sources.
 *
 * Delegates to the wasm build of `ner_curves::curves` (see
 * scripts/build-easing-wasm.mjs). This is the Rust solver linked into the
 * browser — the same Newton + 60-iteration bisection fallback (or early
 * endpoint returns) the native evaluator uses. Regenerating the wasm after a
 * Rust edit also updates whatever this file exports.
 */

import { oct_solve_cubic_bezier, oct_solve_cubic_bezier_derivative } from "./easing.wasm.generated";

/** Evaluate cubic-bezier progress y at normalized x ∈ [0, 1]. */
export function solveCubicBezier(x1: number, y1: number, x2: number, y2: number, x: number): number {
  return oct_solve_cubic_bezier(x1, y1, x2, y2, x);
}

/** Derivative dy/dx of the bezier at solved t (for the graph's Velocity mode). */
export function solveCubicBezierDerivative(x1: number, y1: number, x2: number, y2: number, x: number): number {
  return oct_solve_cubic_bezier_derivative(x1, y1, x2, y2, x);
}
