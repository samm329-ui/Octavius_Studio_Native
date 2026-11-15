// Split module entry point (mechanical restructure — public API unchanged).
/**
 * Keyframe Engine
 * Handles keyframe storage, interpolation (Linear, Bezier, Hold), and value sampling.
 * This is the core animation math — all effect parameters animate through this.
 *
 * Canonical semantics (see Issues/keyframe_system_implementation.md):
 *  - Times are clip-local milliseconds.
 *  - Segment A→B uses A's OUTGOING interpolation (`outgoingInterpolation`
 *    falling back to the legacy `interpolation` field).
 *  - Boolean / enum / discrete values never numerically interpolate (hold).
 *  - Colors interpolate per RGB channel with the segment's eased progress.
 *  - Sampling must remain mathematically identical to the original
 *    implementation; performance work only removes redundant sorting/scanning.
 */
export {
	segmentProgress,
	segmentInterpolation,
	sampleKeyValue,
	sampleKeyframeTrack,
	addKeyframe,
	removeKeyframe,
	moveKeyframe,
	updateKeyframeValue,
	updateKeyframeInterpolation,
	updateKeyframeHandle,
	evaluatePresetProgress,
	clamp01Preset,
	resolveOutgoingHandle,
	resolveIncomingHandle,
} from "./part_01";
export type {
	InterpolationType,
	EasingPresetRef,
	KeyValue,
	KeyValueTypeName,
	KeyframeHandle,
	Keyframe,
	KeyframeTrack,
	HandleSide,
} from "./part_01";
export {
	updateKeyframePreset,
	copyKeyframes,
	pasteKeyframes,
	snapKeyframeTime,
	computeSourceTimeAtFrame,
} from "./part_02";
export type {
	CopiedKeyframe,
	SnapOptions,
} from "./part_02";
