// Split module entry point (mechanical restructure — public API unchanged).
/**
 * engine/commands.ts — FIXED
 *
 * REVIEW FIXES:
 *   1. Opacity normalization — engine stores 0–1 in transform.opacity only.
 *      UI controls pass 0–100; setOpacity() converts at the boundary.
 *      details.opacity is NOT written. One canonical field, one range.
 *
 *   2. No dual-write — setOpacity no longer writes both transform.opacity
 *      and details.opacity. transform.opacity is the authority.
 *
 *   3. Explicit effect commands — applyEffect, removeEffect, updateEffect,
 *      toggleEffect now produce real EditorCommand types that the reducer
 *      handles explicitly. No more marker-style sentinel fields in details.
 *
 *   4. Removed trimClipIn/Out marker approach — replaced with trimClip()
 *      which produces a TRIM_CLIP command the reducer handles directly.
 *
 *   5. Removed updateDisplay marker approach — replaced with setDisplay()
 *      which uses UPDATE_CLIP with real display fields.
 *
 *   6. All commands and the reducer are now fully aligned — every builder
 *      here maps to an explicit reducer case in engine-core.ts.
 */

// ─── Clip CRUD ────────────────────────────────────────────────────────────────
// ─── Lumetri Color Effects ─────────────────────────────────────────────────────────
export {
	addClip,
	deleteClip,
	deleteClips,
	moveClip,
	updateTransform,
	updateDetails,
	updateClipProperties,
	setOpacity,
	applyLocalRender,
	applySegmentCache,
	invalidateSegmentCache,
	restoreUnrendered,
	restoreUnrenderedWithSrc,
	setOpacityRaw,
	setRotation,
	setPosition,
	setScale,
	setFlip,
	setVolume,
	setPlaybackRate,
	setBlur,
	setBrightness,
	trimClip,
	trimClipEdge,
	applyEffect,
	removeEffect,
} from "./part_01";
export {
	updateEffectParams,
	toggleEffect,
	setLumetriParams,
	resetLumetriModuleCommand,
	resetLumetriEffect,
	updateLumetriPath,
	setSelection,
	selectClip,
	clearSelection,
	setPlayhead,
	setZoom,
	setScroll,
	addTrack,
	removeTrack,
	updateTrack,
	setTrackEffects,
	setCanvas,
	setFps,
	undo,
	redo,
	splitClip,
	cloneClip,
	insertTrackAbove,
	insertTrackBelow,
	setRotoscopePanelOpen,
	setRotoscopePanelPosition,
	setTextBehindRotoscopeSubject,
	setClipRotoscopeFlags,
} from "./part_02";
export {
	setAudioGraphPanelOpen,
	setAudioGraphPanelPosition,
	cloneClipToNewLane,
	setClipLabel,
	linkClips,
	unlinkClips,
	mergeClips,
	unmergeClip,
	applyTransition,
	removeTransition,
	updateTransition,
	clearAll,
	setLayout,
	setActiveMenuItem,
	setShowMenuItem,
	setShowControlItem,
	setFloatingControl,
	setDrawerOpen,
	setShowVideoScopes,
	setWorkspace,
	setGuides,
	setGlobalGrading,
	setProjectMasterVolume,
	setCropTarget,
	setCropArea,
	setCropSrc,
	setCropElement,
	setCropState,
	clearCrop,
	setExportState,
	setFolderState,
	setTool,
	addUpload,
	updateUpload,
	removeUpload,
	clearUploads,
	addFolder,
	removeFolder,
	renameFolder,
	moveFileToFolder,
	addMediaAsset,
	setUploadModal,
	setFonts,
	setKeyframeTrack,
	removeKeyframeTrack,
	setKeyframeTracks,
	removeKeyframeTracks,
	clearKeyframesForClip,
	setSceneMoveableRef,
	setBackground,
	setViewTimeline,
	addMarker,
	removeMarker,
	updateMarker,
	moveMarker,
	clearMarkers,
	setPlaying,
	setMarkIn,
	setMarkOut,
	clearMarks,
	setTimelinePlaybackRate,
	rippleDelete,
	resolveOverwrite,
} from "./part_03";
export type { EditorTool } from "./part_03";
