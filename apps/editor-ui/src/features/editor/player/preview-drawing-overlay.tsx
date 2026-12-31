"use client";

import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  useEngineSelector,
  useEngineDispatch,
} from "../engine/engine-provider";
import { selectAllClips, selectCanvasSize } from "../engine/selectors";
import { updateDetails, updateEffectParams } from "../engine/commands";
import { nanoid } from "../engine/engine-core";
import type { Clip, Mask, ClipMasks, MaskPoint } from "../engine/engine-core";
import { useMaskDrawing } from "../panels/mask-drawing-context";
import { getToolCursor } from "../utils/cursors";
import { maskDragRectangle } from "./mask-drag-geometry";

interface DraftRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

interface CanvasPoint {
  x: number;
  y: number;
}

export const PreviewDrawingOverlay = ({
  containerRef,
}: {
  containerRef?: React.RefObject<HTMLElement | null>;
}) => {
  const dispatch = useEngineDispatch();
  const activeTool = useEngineSelector((s) => s.ui?.activeTool ?? "select");
  const canvasSize = useEngineSelector(selectCanvasSize);
  const clips = useEngineSelector(selectAllClips);
  const selectedClipId = useEngineSelector((s) => s.ui?.selection?.[0] ?? null);

  // Mask drawing commits to the target chosen by the panel that entered
  // drawing mode: an applied effect's `effectMasks` bag, or the clip's
  // opacity-mask bag (`details.masks`) when no effect target was supplied.
  const { drawingTarget } = useMaskDrawing();
  const targetClipId = drawingTarget?.clipId ?? selectedClipId;
  const targetEffectId = drawingTarget?.effectId ?? null;
  const targetClip: Clip | undefined = targetClipId
    ? clips.find((c) => c.id === targetClipId)
    : undefined;
  const targetEffect = targetEffectId
    ? targetClip?.appliedEffects?.find((e) => e.id === targetEffectId)
    : undefined;

  const svgRef = useRef<SVGSVGElement | null>(null);
  const gestureRef = useRef<{ pointerId: number; anchor: CanvasPoint } | null>(null);
  const [draftRect, setDraftRect] = useState<DraftRect | null>(null);
  const [draftPoints, setDraftPoints] = useState<CanvasPoint[] | null>(null);

  // A gesture belongs to the tool and target that began it.
  useEffect(() => {
    gestureRef.current = null;
    setDraftRect(null);
    setDraftPoints(null);
  }, [activeTool, targetClipId, targetEffectId]);

  useEffect(() => {
    const cancelOnBlur = () => {
      gestureRef.current = null;
      setDraftRect(null);
      setDraftPoints(null);
    };
    window.addEventListener("blur", cancelOnBlur);
    return () => window.removeEventListener("blur", cancelOnBlur);
  }, []);

  const isPen = activeTool === "pen";
  const isRect = activeTool === "rectangle";
  const isActive = isPen || isRect;
  const canDraw = Boolean(targetClip) && (!targetEffectId || Boolean(targetEffect));

  const existingMasks = useMemo<Mask[]>(() => {
    if (!targetClip) return [];
    if (targetEffectId) {
      const bag = (targetEffect?.params as Record<string, unknown> | undefined)
        ?.effectMasks as ClipMasks | undefined;
      return bag?.masks ?? [];
    }
    const m = (targetClip.details?.masks as ClipMasks | undefined) ?? null;
    return m && m.masks ? m.masks : [];
  }, [targetClip, targetEffect, targetEffectId]);

  const commitMasks = useCallback(
    (masks: Mask[], activeMaskId: string) => {
      if (!targetClip) return;
      if (targetEffectId) {
        if (!targetEffect) return;
        dispatch(
          updateEffectParams(targetClip.id, targetEffectId, {
            ...targetEffect.params,
            effectMasks: { masks, activeMaskId },
          }),
        );
      } else {
        dispatch(updateDetails(targetClip.id, { masks: { masks, activeMaskId } }));
      }
    },
    [targetClip, targetEffect, targetEffectId, dispatch],
  );

  const eventToCanvas = useCallback(
    (e: React.PointerEvent<SVGSVGElement>): CanvasPoint | null => {
      if (!canvasSize) return null;
      const el = svgRef.current;
      if (!el) return null;
      const rect = el.getBoundingClientRect();
      if (rect.width === 0 || rect.height === 0) return null;
      const x = ((e.clientX - rect.left) / rect.width) * canvasSize.width;
      const y = ((e.clientY - rect.top) / rect.height) * canvasSize.height;
      return {
        x: Math.max(0, Math.min(canvasSize.width, x)),
        y: Math.max(0, Math.min(canvasSize.height, y)),
      };
    },
    [canvasSize]
  );

  const handlePointerDown = useCallback(
    (e: React.PointerEvent<SVGSVGElement>) => {
      if (!isActive) return;
      if (!canDraw) return;
      e.preventDefault();
      e.stopPropagation();
      const p = eventToCanvas(e);
      if (!p) return;
      if (gestureRef.current) return;
      gestureRef.current = { pointerId: e.pointerId, anchor: p };
      // Native preview input already owns OS capture. Synthetic bridge events
      // cannot acquire a browser pointer capture.
      if (e.nativeEvent.isTrusted && svgRef.current) svgRef.current.setPointerCapture(e.pointerId);
      if (isRect) {
        setDraftRect({ x: p.x, y: p.y, w: 0, h: 0 });
        setDraftPoints(null);
      } else {
        setDraftPoints([p]);
      }
    },
    [isActive, isRect, canDraw, eventToCanvas]
  );

  const handlePointerMove = useCallback(
    (e: React.PointerEvent<SVGSVGElement>) => {
      if (!isActive) return;
      if (!canDraw) return;
      const gesture = gestureRef.current;
      if (!gesture || gesture.pointerId !== e.pointerId) return;
      const p = eventToCanvas(e);
      if (!p) return;
      if (isRect && draftRect) {
        setDraftRect(maskDragRectangle(gesture.anchor, p));
      } else if (isPen && draftPoints) {
        setDraftPoints([...draftPoints, p]);
      }
    },
    [isActive, isRect, isPen, draftRect, draftPoints, canDraw, eventToCanvas]
  );

  const commitShape = useCallback(() => {
    if (!targetClip) return;
    if (isRect && draftRect && (draftRect.w > 2 || draftRect.h > 2)) {
      const maskId = nanoid();
      const newMask: Mask = {
        id: maskId,
        name: "Rectangle (" + String(existingMasks.length + 1).padStart(2, "0") + ")",
        enabled: true,
        type: "rectangle",
        shape: "rect",
        centerX: draftRect.x + draftRect.w / 2,
        centerY: draftRect.y + draftRect.h / 2,
        radiusX: draftRect.w / 2,
        radiusY: draftRect.h / 2,
        x: draftRect.x,
        y: draftRect.y,
        width: draftRect.w,
        height: draftRect.h,
        cornerRadius: 0,
        points: [],
        closed: true,
        feather: 0,
        opacity: 100,
        expansion: 0,
        inverted: false,
      };
      commitMasks([...existingMasks, newMask], maskId);
      setDraftRect(null);
    } else if (isPen && draftPoints && draftPoints.length >= 3) {
      const dedup = draftPoints.filter((p, i) => {
        if (i === 0) return true;
        const prev = draftPoints[i - 1];
        return Math.hypot(p.x - prev.x, p.y - prev.y) > 2;
      });
      if (dedup.length >= 3) {
        const bx0 = { minX: Infinity, minY: Infinity, maxX: -Infinity, maxY: -Infinity };
        for (const p of dedup) {
          if (p.x < bx0.minX) bx0.minX = p.x;
          if (p.y < bx0.minY) bx0.minY = p.y;
          if (p.x > bx0.maxX) bx0.maxX = p.x;
          if (p.y > bx0.maxY) bx0.maxY = p.y;
        }
        const cx = (bx0.minX + bx0.maxX) / 2;
        const cy = (bx0.minY + bx0.maxY) / 2;
        const rx = (bx0.maxX - bx0.minX) / 2;
        const ry = (bx0.maxY - bx0.minY) / 2;
        const points: MaskPoint[] = dedup.map((p) => ({ x: p.x, y: p.y }));
        const maskId = nanoid();
        const newMask: Mask = {
          id: maskId,
          name: "Pen (" + String(existingMasks.length + 1).padStart(2, "0") + ")",
          enabled: true,
          type: "custom",
          shape: "polygon",
          centerX: cx,
          centerY: cy,
          radiusX: rx,
          radiusY: ry,
          x: bx0.minX,
          y: bx0.minY,
          width: bx0.maxX - bx0.minX,
          height: bx0.maxY - bx0.minY,
          cornerRadius: 0,
          points: points,
          closed: true,
          feather: 0,
          opacity: 100,
          expansion: 0,
          inverted: false,
        };
        commitMasks([...existingMasks, newMask], maskId);
      }
      setDraftPoints(null);
    } else {
      setDraftRect(null);
      setDraftPoints(null);
    }
  }, [isRect, isPen, draftRect, draftPoints, targetClip, existingMasks, commitMasks]);

  const handlePointerUp = useCallback(
    (e: React.PointerEvent<SVGSVGElement>) => {
      if (!isActive || gestureRef.current?.pointerId !== e.pointerId) return;
      gestureRef.current = null;
      try {
        if (svgRef.current) svgRef.current.releasePointerCapture(e.pointerId);
      } catch (_) {}
      commitShape();
    },
    [isActive, commitShape]
  );

  const cancelGesture = useCallback((e: React.PointerEvent<SVGSVGElement>) => {
    if (gestureRef.current?.pointerId !== e.pointerId) return;
    gestureRef.current = null;
    setDraftRect(null);
    setDraftPoints(null);
    try {
      if (svgRef.current?.hasPointerCapture(e.pointerId)) {
        svgRef.current.releasePointerCapture(e.pointerId);
      }
    } catch (_) {}
  }, []);

  if (!canvasSize) return null;
  const showOverlay = isActive;
  const cursor = isActive ? getToolCursor(activeTool) : undefined;

  return (
    <svg
      ref={svgRef}
      data-preview-drawing="true"
      className="absolute inset-0"
      style={{
        width: "100%",
        height: "100%",
        overflow: "visible",
        pointerEvents: showOverlay ? "auto" : "none",
        cursor: cursor,
        zIndex: 50,
      }}
      viewBox={"0 0 " + canvasSize.width + " " + canvasSize.height}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onPointerCancel={cancelGesture}
      onLostPointerCapture={cancelGesture}
      onClick={(e) => e.stopPropagation()}
    >
      {/* Existing masks are drawn (and edited) by MaskOverlayHost; this
          overlay only renders the in-progress draft shape. */}
      {isActive && isRect && draftRect && (draftRect.w > 0 || draftRect.h > 0) && (
        <rect x={draftRect.x} y={draftRect.y} width={draftRect.w} height={draftRect.h}
          fill="rgba(255,255,255,0.12)" stroke="rgba(255,255,255,0.95)" strokeWidth={2} />
      )}
      {isActive && isPen && draftPoints && draftPoints.length >= 1 && (
        <>
          <polyline points={draftPoints.map((p) => p.x + "," + p.y).join(" ")}
            fill="none" stroke="rgba(255,255,255,0.95)" strokeWidth={2} strokeLinejoin="round" strokeLinecap="round" />
          {draftPoints.map((p, i) => (
            <circle key={i} cx={p.x} cy={p.y} r={3} fill="white" />
          ))}
        </>
      )}
      {isActive && !canDraw && (
        <g pointerEvents="none">
          <rect x={0} y={canvasSize.height - 48} width={canvasSize.width} height={48} fill="rgba(0,0,0,0.65)" />
          <text x={canvasSize.width / 2} y={canvasSize.height - 18} textAnchor="middle" fill="white" fontSize={20} fontFamily="sans-serif">
            {targetClip
              ? "Choose an effect on the timeline to draw its mask"
              : `Select a clip on the timeline to draw a ${isPen ? "shape" : "rectangle"} on the preview`}
          </text>
        </g>
      )}
    </svg>
  );
};

export default PreviewDrawingOverlay;
