"use client";

/**
 * player/mask-overlay-host.tsx
 *
 * Mounts the canonical `MaskOverlay` against ENGINE state, so masks are
 * selectable and directly manipulable on the preview (move, resize, rotate,
 * bezier points, feather/expansion handles) instead of only through sliders.
 *
 * Tracking-aware:
 *   - The overlay draws the mask transported by the tracked affine sampled at
 *     the current clip-local playhead (what the renderer outputs).
 *   - Edits arrive in that transported space and are inverse-mapped back into
 *     the seed geometry, so dragging a tracked mask corrects the reference
 *     shape rather than stamping a per-frame position into it.
 *   - A drag is one undo entry (engine batch), and suppresses the Moveable
 *     clip transform via the shared mask-dragging flag.
 */

import React, { useCallback, useMemo, useRef } from "react";
import { useEngineSelector } from "../engine/engine-provider";
import { selectCanvasSize, selectPlayheadTime } from "../engine/selectors";
import type { Clip, ClipMasks, Mask } from "../engine/engine-core";
import { engineStore, nanoid } from "../engine/engine-core";
import { updateDetails, updateEffectParams } from "../engine/commands";
import { dispatchEditorCommand } from "../bridge/dispatch-facade";
import { createGestureBatch } from "../bridge/native-gesture-batch";
import { useKeyframeStore } from "../store/use-keyframe-store";
import { useMaskDrawing } from "../panels/mask-drawing-context";
import { MaskOverlay } from "./mask-overlay";
import { ObjectSelectionOverlay } from "./object-selection-overlay";
import {
	applyTrackedAffineToMask,
	hasAnyMaskTrack,
	invertMaskAffine,
	sampleMaskProperties,
	sampleMaskTrackAffine,
	sampleMaskPath,
} from "./mask-tracking";
import { removeMaskTracks } from "../control-item/common/mask-tracking-actions";

interface ClipLike {
	display?: { from?: number };
	details?: { masks?: ClipMasks };
}

export const MaskOverlayHost: React.FC = () => {
	const { isDrawingMode, drawingTarget, activeMaskTarget, setMaskDragging, exitDrawingMode } = useMaskDrawing();

	const selectionId = useEngineSelector((s) => s.ui?.selection?.[0] ?? null);
	const target = isDrawingMode ? drawingTarget : activeMaskTarget;
	const selectedClipId = target?.clipId ?? selectionId;
	const activeTool = useEngineSelector((s) => s.ui?.activeTool ?? "select");
	const canvas = useEngineSelector(selectCanvasSize);
	const clip = useEngineSelector((s) =>
		selectedClipId ? ((s.clips?.[selectedClipId] as Clip | undefined) ?? null) : null,
	);
	const effectId = target?.effectId;
	const effect = effectId ? clip?.appliedEffects?.find((item) => item.id === effectId) : undefined;

	// Keyframe mutations re-render the overlay (the tracked path is sampled
	// imperatively, so the subscription is the only change signal).
	const { keyframesByClip } = useKeyframeStore();

	const masks: ClipMasks | null = effectId ? ((effect?.params?.effectMasks as ClipMasks | undefined) ?? null) : ((clip?.details?.masks as ClipMasks | undefined) ?? null);
	const hasPathAnim = (masks?.masks ?? []).some(
		(m) => (m.pathKeyframes?.length ?? 0) > 0,
	);
	const trackable = !!selectedClipId && (hasAnyMaskTrack(selectedClipId) || hasPathAnim);

	// While no mask is tracked the playhead cannot move the mask, so the
	// selector collapses to a constant and transport ticks cost no render.
	const playhead = useEngineSelector(
		(s) => (trackable ? selectPlayheadTime(s) : 0),
		{ skipPlayhead: false },
	);

	const localMs = Math.max(0, playhead - (clip?.display?.from ?? 0));

	const displayMasks = useMemo<ClipMasks | null>(() => {
		if (!selectedClipId || !masks || masks.masks.length === 0) return masks;
		if (!trackable) return masks;
		let changed = false;
		const transported = masks.masks.map((mask) => {
			let current = sampleMaskProperties(selectedClipId, mask, localMs);
			if (current !== mask) {
				changed = true;
			}
			if (mask.pathKeyframes && mask.pathKeyframes.length > 0) {
				const sampledPoints = sampleMaskPath(mask, localMs);
				if (sampledPoints !== mask.points) {
					changed = true;
					current = { ...current, points: sampledPoints };
				}
			}
			const affine = sampleMaskTrackAffine(selectedClipId, mask.id, localMs);
			if (affine) {
				changed = true;
				current = applyTrackedAffineToMask(current, affine, canvas.width, canvas.height);
			}
			return current;
		});
		return changed ? { masks: transported, activeMaskId: masks.activeMaskId } : masks;
	}, [selectedClipId, masks, trackable, localMs, canvas.width, canvas.height, keyframesByClip]);

	const commitMasks = useCallback(
		(next: ClipMasks) => {
			if (!selectedClipId) return;
			if (effectId) {
				if (effect) void dispatchEditorCommand(updateEffectParams(selectedClipId, effectId, { ...effect.params, effectMasks: next }));
			} else {
				void dispatchEditorCommand(updateDetails(selectedClipId, { masks: next }));
			}
		},
		[selectedClipId, effectId, effect],
	);

	const handleMaskCreate = useCallback((draft: Partial<Mask>) => {
		if (!selectedClipId || (effectId && !effect)) return;
		const id = nanoid();
		const mask: Mask = {
			id, name: "Custom Mask", enabled: true, type: "custom", shape: "polygon",
			centerX: 0, centerY: 0, radiusX: 0, radiusY: 0, x: 0, y: 0, width: 0, height: 0,
			cornerRadius: 0, points: [], closed: true, feather: 0, opacity: 100, expansion: 0,
			inverted: false, ...draft,
		};
		commitMasks({ masks: [...(masks?.masks ?? []), mask], activeMaskId: id });
		exitDrawingMode();
	}, [selectedClipId, effectId, effect, masks, commitMasks, exitDrawingMode]);

	const handleMaskChange = useCallback(
		(maskId: string, updates: Partial<Mask>) => {
			if (!selectedClipId || !masks) return;
			const index = masks.masks.findIndex((mask) => mask.id === maskId);
			if (index < 0) return;
			const shown = displayMasks?.masks[index] ?? masks.masks[index];
			let next: Mask = { ...shown, ...updates };
			const affine = sampleMaskTrackAffine(selectedClipId, maskId, localMs);
			if (affine) {
				next = applyTrackedAffineToMask(
					next,
					invertMaskAffine(affine),
					canvas.width,
					canvas.height,
				);
			}
			commitMasks({
				masks: masks.masks.map((mask, i) => (i === index ? next : mask)),
				activeMaskId: masks.activeMaskId ?? maskId,
			});
		},
		[selectedClipId, masks, displayMasks, localMs, canvas.width, canvas.height, commitMasks],
	);

	const handleMaskSelect = useCallback(
		(maskId: string) => {
			if (!masks || masks.activeMaskId === maskId) return;
			commitMasks({ masks: masks.masks, activeMaskId: maskId });
		},
		[masks, commitMasks],
	);

	const handleMaskDelete = useCallback(
		(maskId: string) => {
			if (!selectedClipId || !masks) return;
			const remaining = masks.masks.filter((mask) => mask.id !== maskId);
			engineStore.beginBatch();
			try {
				removeMaskTracks(selectedClipId, maskId);
				commitMasks({
					masks: remaining,
					activeMaskId:
						masks.activeMaskId === maskId
							? (remaining[0]?.id ?? null)
							: masks.activeMaskId,
				});
			} finally {
				engineStore.endBatch("Delete mask");
			}
		},
		[selectedClipId, masks, commitMasks],
	);

	const gesture = useMemo(() => createGestureBatch(), []);
	const beforeDrag = useRef<ReturnType<typeof engineStore.captureForBatch> | undefined>(undefined);
	const handleDragStart = useCallback(() => {
		beforeDrag.current = engineStore.captureForBatch();
		gesture.begin();
		setMaskDragging(true);
	}, [gesture, setMaskDragging]);

	const handleDragEnd = useCallback(() => {
		gesture.end("Edit mask");
		beforeDrag.current = undefined;
		setMaskDragging(false);
	}, [gesture, setMaskDragging]);
	const handleDragCancel = useCallback(() => {
		gesture.cancel(beforeDrag.current);
		beforeDrag.current = undefined;
		setMaskDragging(false);
	}, [gesture, setMaskDragging]);

	// Drafting tools own the pointer while active; effect masks are edited by
	// their own inspector target (this overlay is the clip-level surface).
	const drafting = isDrawingMode || activeTool === "pen";
	if (!selectedClipId || (effectId && !effect)) return null;
	if (!drafting && (!displayMasks || displayMasks.masks.length === 0)) return null;

	return (
		<MaskOverlay
			masks={displayMasks}
			canvasWidth={canvas.width}
			canvasHeight={canvas.height}
			selectedClipId={selectedClipId}
			isDrawingMode={drafting}
			onMaskCreate={handleMaskCreate}
			onDrawingCancel={exitDrawingMode}
			onMaskChange={handleMaskChange}
			onMaskDelete={handleMaskDelete}
			onMaskSelect={handleMaskSelect}
			onMaskDragStart={handleDragStart}
			onMaskDragEnd={handleDragEnd}
			onMaskDragCancel={handleDragCancel}
		/>
	);
};

export default MaskOverlayHost;
