// Split module entry point (mechanical restructure — public API unchanged).
/**
 * engine/engine-core.ts — FIXED
 *
 * REVIEW FIXES:
 *   - Reducer now fully aligned with command layer. Every command the builders
 *     can produce is explicitly handled. No "compiles but does nothing" gaps.
 *   - Chose the "plain deep merge" model for UPDATE_CLIP. It handles details,
 *     transform, display, trim, and name — no hidden markers.
 *   - Removed all marker-style sentinel fields (_applyEffect, _trimFrom, etc.)
 *     that the Phase 2 commands.ts was using. Those were structured noise.
 *   - Added explicit APPLY_EFFECT, REMOVE_EFFECT, SET_DISPLAY, UPDATE_TRACK
 *     commands so effect/trim/display intent is unambiguous.
 *   - Opacity is stored as 0–1 in transform.opacity. That is the single
 *     canonical location. details.opacity is not written by the engine.
 *   - beginBatch / endBatch kept for multi-step undo grouping.
 */

// ─── Domain types ─────────────────────────────────────────────────────────────

// Single source of truth for keyframe types (spec Requirement 2).
export type { Keyframe, KeyframeTrack, KeyframeHandle, InterpolationType, KeyValue } from "../../keyframe-engine";
export {
	transitionIntervalMs,
	isVisualTransitionTarget,
	resolveVisualTransitionTarget,
	MASK_COMBINE_OPTIONS,
	normalizeMaskCombine,
} from "./part_01";
export type {
	Project,
	GlobalGradingState,
	UploadedFile,
	ProjectFolder,
	MediaAsset,
	FontData,
	Sequence,
	Track,
	AudioSourceType,
	Clip,
	Transform,
	TransitionPlacement,
	Transition,
	TransitionSource,
	MarkerColor,
	TimelineMarker,
	SourceReview,
	SourceMarker,
	UIState,
	AppliedEffect,
	MaskType,
	MaskShape,
	MaskCombineMode,
	MaskPoint,
} from "./part_01";
export {
	nanoid,
	newEffectId,
} from "./part_02";
export type {
	Mask,
	CustomMaskSegment,
	ClipMasks,
	SubscribeOptions,
} from "./part_02";
