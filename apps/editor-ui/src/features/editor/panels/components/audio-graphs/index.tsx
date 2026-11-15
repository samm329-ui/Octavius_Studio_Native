// Split module entry point (mechanical restructure — public API unchanged).
/**
 * panels/components/audio-graphs.tsx
 * ─────────────────────────────────────────────────────────────────────────────
 * Shared live audio graphs, built to the Octavius Studio graph designs
 * (octavius-audio-graphs.html). All measured graphs read the native
 * AudioSession tap through the shared `audioAnalysisEngine` — never their own
 * Web Audio path. Parameter-derived visualizations are tagged MODEL and never
 * pretend to be measurements.
 *
 * Exports:
 *   VectorscopeGraph — stereo-field scatter (measured tap columns)      [LIVE]
 *   PhaseScopeGraph  — mid/side phase trace (measured tap columns)      [LIVE]
 *   RoomResponseRadar — six-axis reverb parameter radar (decay/size/…)   [MODEL]
 *
 * Grid/well styling follows the FX tokens (bg #080910 wells, #4b485c ring,
 * #343347 hairlines) with the design's purple palette (#b66cff → #8c4ce8).
 */
export {
	VectorscopeGraph,
	PhaseScopeGraph,
} from "./part_01";
export { RoomResponseRadar } from "./part_02";
