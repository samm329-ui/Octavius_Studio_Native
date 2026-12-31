"use client";

import React, { useState, useCallback, useRef, useEffect, useMemo } from "react";
import type { Mask, ClipMasks } from "../engine/engine-core";
import { insertMaskPoint } from "./mask-path-split";
import { translateMaskPoints } from "./mask-drag-geometry";

interface MaskOverlayProps {
  masks: ClipMasks | null;
  canvasWidth: number;
  canvasHeight: number;
  selectedClipId: string | null;
  onMaskChange: (maskId: string, updates: Partial<Mask>) => void;
  onMaskCreate?: (mask: Partial<Mask>) => void;
  onMaskDelete?: (maskId: string) => void;
  onMaskSelect?: (maskId: string) => void;
  isDrawingMode?: boolean;
  onMaskDragStart?: () => void;
  onMaskDragEnd?: () => void;
  onMaskDragCancel?: () => void;
  onDrawingCancel?: () => void;
}

interface Point {
  x: number;
  y: number;
}

const MASK_HANDLE_SIZE = 18;
const ANCHOR_SIZE = 16;
const CENTER_SIZE = 14;
const HANDLE_COLOR = "#3b82f6";
const FEATHER_COLOR = "#fbbf24";
const EXPANSION_COLOR = "#10b981";

export const MaskOverlay: React.FC<MaskOverlayProps> = ({
  masks,
  canvasWidth,
  canvasHeight,
  selectedClipId,
  onMaskChange,
  onMaskCreate,
  onMaskDelete,
  onMaskSelect,
  isDrawingMode = false,
  onMaskDragStart,
  onMaskDragEnd,
  onMaskDragCancel,
  onDrawingCancel,
}) => {
  // ALL hooks must be at the top level - never inside conditional returns
  const [dragState, setDragState] = useState<{
    type: "anchor" | "handle" | "center" | "feather" | "expansion" | "rotation" | "rectCorner" | "rectEdge" | "polygonPoint" | "bezierHandleIn" | "bezierHandleOut" | null;
    anchorIndex: number;
    maskId: string;
    startPos: Point;
    startValues: { centerX: number; centerY: number; radiusX: number; radiusY: number; feather: number; expansion: number; rectX: number; rectY: number; rectW: number; rectH: number; polygonPoints: import("../engine/engine-core").MaskPoint[] };
  } | null>(null);

  const [isDrawing, setIsDrawing] = useState(false);
  const [drawnPoints, setDrawnPoints] = useState<Point[]>([]);
  const [drawnHandles, setDrawnHandles] = useState<{ handleIn?: { x: number; y: number }; handleOut?: { x: number; y: number } }[]>([]);
  const [mousePreviewPos, setMousePreviewPos] = useState<Point | null>(null);
  const [drawingDrag, setDrawingDrag] = useState<{ startPos: Point; currentPos: Point } | null>(null);

  const svgRef = useRef<SVGSVGElement>(null);
  const draggingRef = useRef(false);
  const dragEndRef = useRef(onMaskDragEnd);
  dragEndRef.current = onMaskDragEnd;
  const dragCancelRef = useRef(onMaskDragCancel);
  dragCancelRef.current = onMaskDragCancel;
  const finishDrag = useCallback((cancelled = false) => {
    if (!draggingRef.current) return;
    draggingRef.current = false;
    if (cancelled) dragCancelRef.current?.();
    else dragEndRef.current?.();
  }, []);
  useEffect(() => () => finishDrag(true), [finishDrag]);

  // Multi-mask: use activeMaskId to determine which mask is selected for editing
  const allMasks = masks?.masks ?? [];
  const activeMaskId = masks?.activeMaskId ?? null;
  const currentMask = allMasks.find(m => m.id === activeMaskId) ?? allMasks[0] ?? null;

  // Determine which mode to render
  const showDrawingMode = isDrawingMode && selectedClipId;
  const showMaskEditor = currentMask && selectedClipId && !showDrawingMode && currentMask.enabled;
  const showNothing = !showDrawingMode && !showMaskEditor;

  // Clear drawn points - cancel drawing
  const handleClearPoints = useCallback(() => {
    setDrawnPoints([]);
    setDrawnHandles([]);
    setIsDrawing(false);
    setMousePreviewPos(null);
  }, []);

  useEffect(() => {
    if (!showDrawingMode) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.target instanceof HTMLElement && /^(INPUT|TEXTAREA|SELECT)$/.test(event.target.tagName)) return;
      if (event.key === "Escape") { event.preventDefault(); handleClearPoints(); setDrawingDrag(null); onDrawingCancel?.(); }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [showDrawingMode, handleClearPoints, onDrawingCancel]);

  // Handle mouse leave from drawing area - hide preview line only, don't cancel
  const handleMouseLeave = useCallback(() => {
    setMousePreviewPos(null);
  }, []);

  // Create mask from drawn points - save as polygon with actual points
  const handleCreateMaskFn = useCallback(() => {
    if (drawnPoints.length >= 3 && onMaskCreate) {
      // Remove near-duplicate points (from double-click adding two points at same position)
      const deduped = drawnPoints.filter((p, i) => {
        if (i === 0) return true;
        const prev = drawnPoints[i - 1];
        const dist = Math.sqrt((p.x - prev.x) ** 2 + (p.y - prev.y) ** 2);
        return dist > 5;
      });
      // Also remove last point if it's too close to first (closing artifact)
      const cleaned = deduped.length >= 3 ? deduped : drawnPoints;
      const ptsToUse = cleaned;

      const bounds = ptsToUse.reduce(
        (acc, p) => ({
          minX: Math.min(acc.minX, p.x),
          minY: Math.min(acc.minY, p.y),
          maxX: Math.max(acc.maxX, p.x),
          maxY: Math.max(acc.maxY, p.y),
        }),
        { minX: Infinity, minY: Infinity, maxX: -Infinity, maxY: -Infinity }
      );
      const cx = (bounds.minX + bounds.maxX) / 2;
      const cy = (bounds.minY + bounds.maxY) / 2;
      const rx = (bounds.maxX - bounds.minX) / 2;
      const ry = (bounds.maxY - bounds.minY) / 2;

      // Merge drawn handles into MaskPoint[], using deduped indices
      const maskPoints: import("../engine/engine-core").MaskPoint[] = ptsToUse.map((p) => {
        // Find original index for handle lookup
        const origIdx = drawnPoints.indexOf(p);
        const h = drawnHandles[origIdx];
        return {
          x: p.x,
          y: p.y,
          ...(h?.handleIn ? { handleIn: h.handleIn } : {}),
          ...(h?.handleOut ? { handleOut: h.handleOut } : {}),
        };
      });

      onMaskCreate({
        type: "custom",
        shape: "polygon",
        centerX: cx,
        centerY: cy,
        radiusX: rx,
        radiusY: ry,
        x: bounds.minX,
        y: bounds.minY,
        width: bounds.maxX - bounds.minX,
        height: bounds.maxY - bounds.minY,
        enabled: true,
        name: "Custom Mask",
        points: maskPoints,
        closed: true,
      });
      setDrawnPoints([]);
      setDrawnHandles([]);
      setIsDrawing(false);
      setMousePreviewPos(null);
      setDrawingDrag(null);
    }
  }, [drawnPoints, drawnHandles, onMaskCreate]);

  // Helper to get mouse position in canvas coordinates
  const getMousePos = useCallback((e: React.MouseEvent): Point => {
    if (!svgRef.current) return { x: 0, y: 0 };
    const rect = svgRef.current.getBoundingClientRect();
    const scaleX = canvasWidth / rect.width;
    const scaleY = canvasHeight / rect.height;
    return {
      x: (e.clientX - rect.left) * scaleX,
      y: (e.clientY - rect.top) * scaleY,
    };
  }, [canvasWidth, canvasHeight]);

  // Handle mousedown for drawing points (pen tool mode — supports click+drag for bezier handles)
  const handleDrawingMouseDown = useCallback((e: React.MouseEvent) => {
    if (!showDrawingMode || !svgRef.current) return;
    e.stopPropagation();
    const rect = svgRef.current.getBoundingClientRect();
    const scaleX = canvasWidth / rect.width;
    const scaleY = canvasHeight / rect.height;
    const x = (e.clientX - rect.left) * scaleX;
    const y = (e.clientY - rect.top) * scaleY;

    // Check if clicked near first point to close the polygon
    if (drawnPoints.length >= 3) {
      const firstPoint = drawnPoints[0];
      const dist = Math.sqrt(Math.pow(x - firstPoint.x, 2) + Math.pow(y - firstPoint.y, 2));
      if (dist < 30) {
        handleCreateMaskFn();
        return;
      }
    }

    // Start drag tracking — if user drags, we'll create bezier handles
    setDrawingDrag({ startPos: { x, y }, currentPos: { x, y } });
  }, [showDrawingMode, drawnPoints, canvasWidth, canvasHeight, handleCreateMaskFn]);

  // Handle mouseup for finalizing a drawn point
  const handleDrawingMouseUp = useCallback((e: React.MouseEvent) => {
    if (!drawingDrag || !svgRef.current) return;
    const rect = svgRef.current.getBoundingClientRect();
    const scaleX = canvasWidth / rect.width;
    const scaleY = canvasHeight / rect.height;
    const endX = (e.clientX - rect.left) * scaleX;
    const endY = (e.clientY - rect.top) * scaleY;
    const dx = endX - drawingDrag.startPos.x;
    const dy = endY - drawingDrag.startPos.y;
    const dragDist = Math.sqrt(dx * dx + dy * dy);

    const pt = drawingDrag.startPos;
    if (dragDist > 5) {
      // Dragged: create bezier handles (handleOut = drag end, handleIn = mirror)
      const handleOut = { x: endX, y: endY };
      const handleIn = { x: pt.x - dx, y: pt.y - dy };
      setDrawnPoints(prev => [...prev, pt]);
      setDrawnHandles(prev => [...prev, { handleIn, handleOut }]);
    } else {
      // Clicked: corner point (no handles)
      setDrawnPoints(prev => [...prev, pt]);
      setDrawnHandles(prev => [...prev, {}]);
    }
    setIsDrawing(true);
    setDrawingDrag(null);
  }, [drawingDrag, canvasWidth, canvasHeight]);

  // Handle mouse move for preview line
  const handleMouseMove = useCallback((e: React.MouseEvent) => {
    if (!showDrawingMode || !svgRef.current) return;
    
    const rect = svgRef.current.getBoundingClientRect();
    const scaleX = canvasWidth / rect.width;
    const scaleY = canvasHeight / rect.height;
    const mousePos = {
      x: (e.clientX - rect.left) * scaleX,
      y: (e.clientY - rect.top) * scaleY,
    };
    setMousePreviewPos(mousePos);
  }, [showDrawingMode, canvasWidth, canvasHeight]);

  // Handle double click to close polygon
  const handleDoubleClick = useCallback((e: React.MouseEvent) => {
    if (!showDrawingMode || drawnPoints.length < 3) return;
    
    e.stopPropagation();
    handleCreateMaskFn();
  }, [showDrawingMode, drawnPoints.length, handleCreateMaskFn]);

  // Calculate mask geometry for a given mask
  const calcMaskGeometry = useCallback((mask: Mask | null) => {
    if (!mask) {
      return {
        cx: canvasWidth / 2, cy: canvasHeight / 2,
        rx: canvasWidth * 0.3, ry: canvasHeight * 0.3,
        rectX: 0, rectY: 0, rectW: canvasWidth, rectH: canvasHeight,
        feather: 0, expansion: 0, isOval: true, isCustom: false,
      };
    }
    const isOval = mask.type === "oval";
    const isCustom = mask.type === "custom";
    const cx = mask.centerX ?? canvasWidth / 2;
    const cy = mask.centerY ?? canvasHeight / 2;
    let rx = mask.radiusX ?? canvasWidth * 0.3;
    let ry = mask.radiusY ?? canvasHeight * 0.3;
    let rectX = mask.x ?? cx - rx;
    let rectY = mask.y ?? cy - ry;
    let rectW = mask.width ?? rx * 2;
    let rectH = mask.height ?? ry * 2;
    const expansion = mask.expansion || 0;
    rx = Math.max(0, rx + expansion);
    ry = Math.max(0, ry + expansion);
    const rectCenterX = rectX + rectW / 2;
    const rectCenterY = rectY + rectH / 2;
    rectX = rectCenterX - (rectW / 2 + expansion);
    rectY = rectCenterY - (rectH / 2 + expansion);
    rectW = rectW + expansion * 2;
    rectH = rectH + expansion * 2;
    return { cx, cy, rx, ry, rectX, rectY, rectW, rectH, feather: mask.feather || 0, expansion, isOval, isCustom };
  }, [canvasWidth, canvasHeight]);

  // Active mask geometry (for handles)
  const maskGeometry = useMemo(() => calcMaskGeometry(currentMask), [calcMaskGeometry, currentMask]);

  // Handle mouse down for dragging
  const handleMouseDown = useCallback(
    (e: React.MouseEvent, type: "anchor" | "handle" | "center" | "feather" | "expansion" | "rotation" | "rectCorner" | "rectEdge" | "polygonPoint" | "bezierHandleIn" | "bezierHandleOut", targetMaskId?: string, anchorIndex?: number) => {
      e.stopPropagation();
      e.preventDefault(); // Prevent click from bubbling to player seek handler
      // If clicking on an inactive mask, select it first
      if (targetMaskId && targetMaskId !== activeMaskId && onMaskSelect) {
        onMaskSelect(targetMaskId);
      }
      if (draggingRef.current) return;
      draggingRef.current = true;
      onMaskDragStart?.();
      setDragState({
        type,
        anchorIndex: anchorIndex ?? 0,
        maskId: targetMaskId || currentMask?.id || "",
        startPos: getMousePos(e),
        startValues: {
          centerX: maskGeometry.cx,
          centerY: maskGeometry.cy,
          radiusX: maskGeometry.rx,
          radiusY: maskGeometry.ry,
          feather: maskGeometry.feather,
          expansion: maskGeometry.expansion,
          rectX: maskGeometry.rectX,
          rectY: maskGeometry.rectY,
          rectW: maskGeometry.rectW,
          rectH: maskGeometry.rectH,
          polygonPoints: currentMask?.points || [],
        },
      });
    },
    [getMousePos, maskGeometry, currentMask, activeMaskId, onMaskSelect, onMaskDragStart]
  );

  // Handle mouse up
  const handleMouseUp = useCallback(() => {
    setDragState(null);
    onMaskDragEnd?.();
  }, [onMaskDragEnd]);

  useEffect(() => {
    const cancel = () => {
      if (dragState) {
        setDragState(null);
        finishDrag(true);
      }
      setDrawingDrag(null);
      setMousePreviewPos(null);
    };
    window.addEventListener("octavius-mask-input-cancel", cancel);
    return () => window.removeEventListener("octavius-mask-input-cancel", cancel);
  }, [dragState, finishDrag]);

  // Global mouse event handlers
  useEffect(() => {
    if (!dragState || !currentMask || !svgRef.current) return;

    const handleGlobalMouseMove = (e: MouseEvent) => {
      if (!dragState || !currentMask || !svgRef.current) return;
      e.preventDefault(); // Prevent browser defaults during drag (text selection, etc.)

      const rect = svgRef.current.getBoundingClientRect();
      const scaleX = canvasWidth / rect.width;
      const scaleY = canvasHeight / rect.height;

      const mousePos = {
        x: (e.clientX - rect.left) * scaleX,
        y: (e.clientY - rect.top) * scaleY,
      };

      // startPos is already in canvas coordinates from getMousePos — do NOT scale again
      const dx = mousePos.x - dragState.startPos.x;
      const dy = mousePos.y - dragState.startPos.y;

      let updates: Partial<Mask> = {};

      if (dragState.type === "center") {
        if (currentMask.type === "custom" && currentMask.points && currentMask.points.length > 0) {
          // Custom masks: translate all points
          updates.points = translateMaskPoints(dragState.startValues.polygonPoints, dx, dy);
        } else if (currentMask.type === "rectangle") {
          // Rectangle masks use x/y for position
          updates.x = dragState.startValues.rectX + dx;
          updates.y = dragState.startValues.rectY + dy;
        } else {
          // Oval masks use centerX/centerY
          updates.centerX = dragState.startValues.centerX + dx;
          updates.centerY = dragState.startValues.centerY + dy;
        }
      } else if (dragState.type === "anchor") {
        const baseRx = dragState.startValues.radiusX;
        const baseRy = dragState.startValues.radiusY;
        
        if (dragState.anchorIndex === 0) {
          const newRy = Math.max(10, baseRy - dy);
          updates.radiusY = newRy;
        } else if (dragState.anchorIndex === 1) {
          const newRx = Math.max(10, baseRx - dx);
          updates.radiusX = newRx;
        } else if (dragState.anchorIndex === 2) {
          const newRy = Math.max(10, baseRy + dy);
          updates.radiusY = newRy;
        } else if (dragState.anchorIndex === 3) {
          const newRx = Math.max(10, baseRx + dx);
          updates.radiusX = newRx;
        }
      } else if (dragState.type === "feather") {
        const distFromCenter = Math.sqrt(
          Math.pow(mousePos.x - maskGeometry.cx, 2) + Math.pow(mousePos.y - maskGeometry.cy, 2)
        );
        const minRadius = Math.min(maskGeometry.rx, maskGeometry.ry);
        const newFeather = Math.max(0, distFromCenter - minRadius);
        updates.feather = Math.min(300, newFeather);
      } else if (dragState.type === "expansion") {
        const distX = mousePos.x - maskGeometry.cx;
        const newExpansion = distX - dragState.startValues.radiusX;
        updates.expansion = Math.min(300, Math.max(-300, newExpansion));
      } else if (dragState.type === "rotation") {
        const cx = dragState.startValues.centerX;
        const cy = dragState.startValues.centerY;
        const angleRad = Math.atan2(mousePos.y - cy, mousePos.x - cx);
        let deg = Math.round((angleRad * 180) / Math.PI + 90);
        while (deg > 180) deg -= 360;
        while (deg < -180) deg += 360;
        updates.rotation = deg;
      } else if (dragState.type === "rectCorner") {
        const baseX = dragState.startValues.rectX;
        const baseY = dragState.startValues.rectY;
        const baseW = dragState.startValues.rectW;
        const baseH = dragState.startValues.rectH;
        
        let newX = baseX, newY = baseY, newW = baseW, newH = baseH;
        
        if (dragState.anchorIndex === 0) {
          newX = baseX + dx;
          newY = baseY + dy;
          newW = baseW - dx;
          newH = baseH - dy;
        } else if (dragState.anchorIndex === 1) {
          newY = baseY + dy;
          newW = baseW + dx;
          newH = newH - dy;
        } else if (dragState.anchorIndex === 2) {
          newW = newW + dx;
          newH = newH + dy;
        } else if (dragState.anchorIndex === 3) {
          newX = baseX + dx;
          newW = newW - dx;
          newH = newH + dy;
        }
        
        if (newW > 20 && newH > 20) {
          updates.x = newX;
          updates.y = newY;
          updates.width = newW;
          updates.height = newH;
        }
      } else if (dragState.type === "rectEdge") {
        const baseX = dragState.startValues.rectX;
        const baseY = dragState.startValues.rectY;
        const baseW = dragState.startValues.rectW;
        const baseH = dragState.startValues.rectH;
        
        let newX = baseX, newY = baseY, newW = baseW, newH = baseH;
        
        if (dragState.anchorIndex === 0) {
          newY = baseY + dy;
          newH = newH - dy;
        } else if (dragState.anchorIndex === 1) {
          newW = newW + dx;
        } else if (dragState.anchorIndex === 2) {
          newH = newH + dy;
        } else if (dragState.anchorIndex === 3) {
          newX = baseX + dx;
          newW = newW - dx;
        }
        
        if (newW > 20 && newH > 20) {
          updates.x = newX;
          updates.y = newY;
          updates.width = newW;
          updates.height = newH;
        }
      } else if (dragState.type === "polygonPoint" && dragState.startValues.polygonPoints) {
        // Move individual point in polygon (and its handles)
        const idx = dragState.anchorIndex;
        const origPt = dragState.startValues.polygonPoints[idx];
        const newX = origPt.x + dx;
        const newY = origPt.y + dy;
        const newPoints = [...dragState.startValues.polygonPoints];
        newPoints[idx] = {
          ...origPt,
          x: newX,
          y: newY,
          ...(origPt.handleIn ? { handleIn: { x: origPt.handleIn.x + dx, y: origPt.handleIn.y + dy } } : {}),
          ...(origPt.handleOut ? { handleOut: { x: origPt.handleOut.x + dx, y: origPt.handleOut.y + dy } } : {}),
        };
        updates.points = newPoints;
      } else if ((dragState.type === "bezierHandleIn" || dragState.type === "bezierHandleOut") && dragState.startValues.polygonPoints) {
        // Move bezier handle
        const idx = dragState.anchorIndex;
        const origPt = dragState.startValues.polygonPoints[idx];
        const newPoints = [...dragState.startValues.polygonPoints];
        const newHandle = {
          x: (dragState.type === "bezierHandleIn" ? (origPt.handleIn?.x ?? origPt.x) : (origPt.handleOut?.x ?? origPt.x)) + dx,
          y: (dragState.type === "bezierHandleIn" ? (origPt.handleIn?.y ?? origPt.y) : (origPt.handleOut?.y ?? origPt.y)) + dy,
        };
        if (dragState.type === "bezierHandleIn") {
          newPoints[idx] = { ...origPt, handleIn: newHandle };
        } else {
          newPoints[idx] = { ...origPt, handleOut: newHandle };
        }
        updates.points = newPoints;
      }

      onMaskChange(currentMask.id, updates);
    };

    const handleGlobalMouseUp = (e: MouseEvent) => {
      e.preventDefault();
      setDragState(null);
      finishDrag();
    };

    window.addEventListener("mousemove", handleGlobalMouseMove);
    window.addEventListener("mouseup", handleGlobalMouseUp);
    return () => {
      window.removeEventListener("mousemove", handleGlobalMouseMove);
      window.removeEventListener("mouseup", handleGlobalMouseUp);
    };
  }, [dragState, currentMask, canvasWidth, canvasHeight, maskGeometry, onMaskChange, finishDrag]);

  // Helper: build SVG path d from points with optional bezier handles
  const buildPathD = useCallback((pts: { x: number; y: number }[], handles?: { handleIn?: { x: number; y: number }; handleOut?: { x: number; y: number } }[], closed = false) => {
    if (pts.length < 2) return "";
    let d = `M ${pts[0].x} ${pts[0].y}`;
    for (let i = 1; i < pts.length; i++) {
      const prev = pts[i - 1];
      const curr = pts[i];
      const prevH = handles?.[i - 1]?.handleOut;
      const currH = handles?.[i]?.handleIn;
      if (prevH || currH) {
        const cp1 = prevH || prev;
        const cp2 = currH || curr;
        d += ` C ${cp1.x} ${cp1.y} ${cp2.x} ${cp2.y} ${curr.x} ${curr.y}`;
      } else {
        d += ` L ${curr.x} ${curr.y}`;
      }
    }
    if (closed && pts.length >= 3) {
      const last = pts[pts.length - 1];
      const first = pts[0];
      const lastH = handles?.[pts.length - 1]?.handleOut;
      const firstH = handles?.[0]?.handleIn;
      if (lastH || firstH) {
        const cp1 = lastH || last;
        const cp2 = firstH || first;
        d += ` C ${cp1.x} ${cp1.y} ${cp2.x} ${cp2.y} ${first.x} ${first.y}`;
      }
      d += " Z";
    }
    return d;
  }, []);

  // If nothing to show
  if (showNothing) {
    return null;
  }

  // Render drawing mode UI - PEN TOOL
  if (showDrawingMode) {
    const hasAnyHandles = drawnHandles.some(h => h.handleIn || h.handleOut);
    // Build path from drawn points
    const pathD = hasAnyHandles
      ? buildPathD(drawnPoints, drawnHandles, false)
      : "";

    return (
      <svg
        ref={svgRef}
        data-mask-overlay="true"
        data-mask-drawing="true"
        className="absolute inset-0 mask-overlay-svg"
        style={{
          width: "100%",
          height: "100%",
          overflow: "hidden",
          pointerEvents: "auto",
          cursor: "crosshair",
          zIndex: 9999,
        }}
        viewBox={`0 0 ${canvasWidth} ${canvasHeight}`}
        onClick={(e) => { e.stopPropagation(); e.preventDefault(); }}
        onMouseDown={(e) => handleDrawingMouseDown(e)}
        onMouseUp={(e) => handleDrawingMouseUp(e)}
        onMouseMove={(e) => { e.stopPropagation(); handleMouseMove(e); }}
        onMouseLeave={() => handleMouseLeave()}
        onDoubleClick={handleDoubleClick}
      >
        {/* Drawing mode status bar */}
        <rect data-editor-chrome="true" x="0" y="0" width={canvasWidth} height="28" fill="rgba(0,0,0,0.6)" />
        <text x="8" y="19" fill="white" fontSize="12" fontFamily="system-ui">
          DRAWING MODE — Click to place points · Double-click to close · {drawnPoints.length} point{drawnPoints.length !== 1 ? 's' : ''}
        </text>

        {/* Center hint when no points yet */}
        {drawnPoints.length === 0 && (
          <text
            x={canvasWidth / 2}
            y={canvasHeight / 2}
            fill="white"
            fontSize={18}
            textAnchor="middle"
            opacity={0.9}
            fontFamily="system-ui"
          >
            Click on the video to place mask points
          </text>
        )}

        {/* Drawn polygon — use path for bezier curves, polygon for straight lines */}
        {drawnPoints.length >= 2 && hasAnyHandles && (
          <path
            d={pathD}
            fill="rgba(59, 130, 246, 0.15)"
            stroke={HANDLE_COLOR}
            strokeWidth={2}
          />
        )}
        {drawnPoints.length >= 2 && !hasAnyHandles && (
          <polygon
            points={drawnPoints.map(p => `${p.x},${p.y}`).join(" ")}
            fill="rgba(59, 130, 246, 0.15)"
            stroke={HANDLE_COLOR}
            strokeWidth={2}
          />
        )}

        {/* Drag preview — show handle line while dragging */}
        {drawingDrag && (
          <>
            <line
              x1={drawingDrag.startPos.x} y1={drawingDrag.startPos.y}
              x2={drawingDrag.currentPos.x} y2={drawingDrag.currentPos.y}
              stroke={HANDLE_COLOR} strokeWidth={1.5} strokeDasharray="4 4" opacity={0.7}
            />
            {/* Mirror handle preview */}
            <line
              x1={drawingDrag.startPos.x} y1={drawingDrag.startPos.y}
              x2={2 * drawingDrag.startPos.x - drawingDrag.currentPos.x}
              y2={2 * drawingDrag.startPos.y - drawingDrag.currentPos.y}
              stroke={HANDLE_COLOR} strokeWidth={1.5} strokeDasharray="4 4" opacity={0.4}
            />
          </>
        )}

        {/* Preview line from last point to mouse */}
        {drawnPoints.length >= 1 && mousePreviewPos && !drawingDrag && (
          <line
            x1={drawnPoints[drawnPoints.length - 1].x}
            y1={drawnPoints[drawnPoints.length - 1].y}
            x2={mousePreviewPos.x}
            y2={mousePreviewPos.y}
            stroke={HANDLE_COLOR}
            strokeWidth={1.5}
            strokeDasharray="4 4"
            opacity={0.7}
          />
        )}
        
        {/* Close preview line when hovering near first point (after 3+ points) */}
        {drawnPoints.length >= 3 && mousePreviewPos && (
          (() => {
            const firstPoint = drawnPoints[0];
            const dist = Math.sqrt(
              Math.pow(mousePreviewPos.x - firstPoint.x, 2) + 
              Math.pow(mousePreviewPos.y - firstPoint.y, 2)
            );
            const nearFirst = dist < 30;
            return nearFirst ? (
              <line
                x1={drawnPoints[drawnPoints.length - 1].x}
                y1={drawnPoints[drawnPoints.length - 1].y}
                x2={firstPoint.x}
                y2={firstPoint.y}
                stroke="#10b981"
                strokeWidth={3}
                opacity={0.9}
              />
            ) : null;
          })()
        )}
        
        {/* Drawn points + bezier handles */}
        {drawnPoints.map((point, i) => {
          const h = drawnHandles[i];
          return (
            <g key={i}>
              {/* Handle lines + circles */}
              {h?.handleIn && (
                <>
                  <line x1={point.x} y1={point.y} x2={h.handleIn.x} y2={h.handleIn.y}
                    stroke={HANDLE_COLOR} strokeWidth={1.5} opacity={0.6} />
                  <circle cx={h.handleIn.x} cy={h.handleIn.y} r={4}
                    fill={HANDLE_COLOR} stroke="white" strokeWidth={1.5} />
                </>
              )}
              {h?.handleOut && (
                <>
                  <line x1={point.x} y1={point.y} x2={h.handleOut.x} y2={h.handleOut.y}
                    stroke={HANDLE_COLOR} strokeWidth={1.5} opacity={0.6} />
                  <circle cx={h.handleOut.x} cy={h.handleOut.y} r={4}
                    fill={HANDLE_COLOR} stroke="white" strokeWidth={1.5} />
                </>
              )}
              {/* Anchor point */}
              <circle cx={point.x} cy={point.y} r={i === 0 ? 8 : 5}
                fill={i === 0 ? "#10b981" : HANDLE_COLOR} stroke="white" strokeWidth={2} />
            </g>
          );
        })}
        
        {/* Point numbers (except when too many) */}
        {drawnPoints.length > 0 && drawnPoints.length <= 10 && drawnPoints.map((point, i) => (
          <text
            key={`num-${i}`}
            x={point.x + 12}
            y={point.y + 4}
            fill="white"
            fontSize={10}
            opacity={0.8}
          >
            {i + 1}
          </text>
        ))}
        
        {/* Close polygon hint - when near first point */}
        {drawnPoints.length >= 3 && mousePreviewPos && (
          (() => {
            const firstPoint = drawnPoints[0];
            const dist = Math.sqrt(
              Math.pow(mousePreviewPos.x - firstPoint.x, 2) + 
              Math.pow(mousePreviewPos.y - firstPoint.y, 2)
            );
            if (dist < 30) {
              return (
                <g>
                  <circle
                    cx={firstPoint.x}
                    cy={firstPoint.y}
                    r={20}
                    fill="rgba(16, 185, 129, 0.3)"
                    stroke="#10b981"
                    strokeWidth={2}
                  />
                  <text
                    x={canvasWidth / 2}
                    y={canvasHeight - 50}
                    fill="#10b981"
                    fontSize={14}
                    textAnchor="middle"
                    fontWeight="bold"
                  >
                    Click near first point to close mask
                  </text>
                </g>
              );
            }
            return null;
          })()
        )}
        
        {/* Bottom instructions */}
        {drawnPoints.length >= 3 && (
          <text
            x={canvasWidth / 2}
            y={canvasHeight - 30}
            fill="white"
            fontSize={12}
            textAnchor="middle"
            opacity={0.7}
          >
            Double-click or click near first point to complete mask | Press ESC to cancel
          </text>
        )}
        {drawnPoints.length > 0 && drawnPoints.length < 3 && (
          <text
            x={canvasWidth / 2}
            y={canvasHeight - 30}
            fill="white"
            fontSize={12}
            textAnchor="middle"
            opacity={0.7}
          >
            Draw at least 3 points
          </text>
        )}
        
        {/* Clear button */}
        {drawnPoints.length > 0 && (
          <g
            data-editor-chrome="true"
            style={{ cursor: "pointer" }}
            onClick={(e) => {
              e.stopPropagation();
              handleClearPoints();
            }}
          >
            <rect
              x={canvasWidth - 80}
              y={10}
              width={70}
              height={24}
              rx={4}
              fill="rgba(239, 68, 68, 0.8)"
            />
            <text
              x={canvasWidth - 45}
              y={25}
              fill="white"
              fontSize={12}
              textAnchor="middle"
            >
              Clear
            </text>
          </g>
        )}
      </svg>
    );
  }

  // ─── Render all masks ───
  // Inactive masks: dimmed shapes only (click to select)
  // Active mask: full shape + handles + feather/expansion controls

  const renderInactiveMask = (mask: Mask) => {
    const geo = calcMaskGeometry(mask);
    const isActive = mask.id === activeMaskId;
    if (isActive) return null; // rendered separately with handles
    if (!mask.enabled) return null;

    const dimOpacity = 0.4;
    const handleClick = (e: React.MouseEvent) => {
      e.stopPropagation();
      onMaskSelect?.(mask.id);
    };

    if (mask.type === "oval") {
      return (
        <g key={mask.id} opacity={dimOpacity}>
          <ellipse
            cx={geo.cx} cy={geo.cy} rx={geo.rx} ry={geo.ry}
            fill="rgba(59, 130, 246, 0.05)"
            stroke={HANDLE_COLOR}
            strokeWidth={1.5}
            strokeDasharray="6 4"
            className="pointer-events-auto cursor-pointer"
            onClick={handleClick}
          />
        </g>
      );
    }
    if (mask.type === "rectangle") {
      return (
        <g key={mask.id} opacity={dimOpacity}>
          <rect
            x={geo.rectX} y={geo.rectY} width={geo.rectW} height={geo.rectH}
            fill="rgba(59, 130, 246, 0.05)"
            stroke={HANDLE_COLOR}
            strokeWidth={1.5}
            strokeDasharray="6 4"
            className="pointer-events-auto cursor-pointer"
            onClick={handleClick}
          />
        </g>
      );
    }
    if (mask.type === "custom" && mask.points && mask.points.length >= 3) {
      return (
        <g key={mask.id} opacity={dimOpacity}>
          <polygon
            points={mask.points.map(p => `${p.x},${p.y}`).join(" ")}
            fill="rgba(59, 130, 246, 0.05)"
            stroke={HANDLE_COLOR}
            strokeWidth={1.5}
            strokeDasharray="6 4"
            className="pointer-events-auto cursor-pointer"
            onClick={handleClick}
          />
        </g>
      );
    }
    return null;
  };

  const renderActiveMask = () => {
    if (!currentMask || !currentMask.enabled) return null;
    const { cx, cy, rx, ry, rectX, rectY, rectW, rectH, feather, isOval, isCustom } = maskGeometry;
    const featherRx = rx + feather;
    const featherRy = ry + feather;
    const isRectShaped = !isOval && !isCustom;
    const showCustomHandles = isCustom && currentMask.points && currentMask.points.length >= 3;

    const ovalPoints = [
      { x: cx, y: cy - ry },
      { x: cx + rx, y: cy },
      { x: cx, y: cy + ry },
      { x: cx - rx, y: cy },
    ];

    return (
      <g onClick={(e) => { e.stopPropagation(); e.preventDefault(); }}>
        {/* Feather guides */}
        {feather > 0 && isOval && (
          <ellipse cx={cx} cy={cy} rx={featherRx} ry={featherRy}
            fill="none" stroke={FEATHER_COLOR} strokeWidth={2} strokeDasharray="8 6" opacity={0.7} />
        )}
        {feather > 0 && !isOval && !isCustom && (
          <rect x={rectX - feather} y={rectY - feather} width={rectW + feather * 2} height={rectH + feather * 2}
            fill="none" stroke={FEATHER_COLOR} strokeWidth={2} strokeDasharray="8 6" opacity={0.7} />
        )}

        {/* Shape + handles */}
        {isOval ? (
          <>
            <ellipse cx={cx} cy={cy} rx={rx} ry={ry}
              fill="rgba(59, 130, 246, 0.05)" stroke={HANDLE_COLOR} strokeWidth={2}
              className="pointer-events-auto"
              onMouseDown={(e) => { e.stopPropagation(); handleMouseDown(e, "center", currentMask.id, 0); }}
              style={{ cursor: "move" }} />
            {ovalPoints.map((point, i) => {
              const cursors = ["ns-resize", "ew-resize", "ns-resize", "ew-resize"];
              return (
                <rect key={i} x={point.x - ANCHOR_SIZE / 2} y={point.y - ANCHOR_SIZE / 2}
                  width={ANCHOR_SIZE} height={ANCHOR_SIZE} fill="#1e40af" stroke={HANDLE_COLOR}
                  strokeWidth={2} rx={4} className="pointer-events-auto cursor-pointer"
                  onMouseDown={(e) => handleMouseDown(e, "anchor", currentMask.id, i)}
                  style={{ cursor: cursors[i] }} />
              );
            })}
          </>
        ) : isCustom && showCustomHandles ? (() => {
          const pts = currentMask.points!;
          const hasHandles = pts.some(p => p.handleIn || p.handleOut);
          const pathD = hasHandles ? buildPathD(pts, pts.map(p => ({ handleIn: p.handleIn, handleOut: p.handleOut })), true) : "";
          const handleOutlineClick = (e: React.MouseEvent) => {
            if (e.altKey) return;
            const mouse = getMousePos(e);
            const screenWidth = svgRef.current?.getBoundingClientRect().width ?? canvasWidth;
            const nextPts = insertMaskPoint(pts, mouse, `pt_${Date.now()}`, 8 * canvasWidth / Math.max(1, screenWidth));
            if (nextPts) {
              e.stopPropagation();
              e.preventDefault();
              onMaskChange?.(currentMask.id, { points: nextPts });
            }
          };
          return (
            <>
              {/* Shape outline */}
              {hasHandles ? (
                <path d={pathD} fill="rgba(59, 130, 246, 0.05)" stroke={HANDLE_COLOR} strokeWidth={2}
                  className="pointer-events-auto"
                  onClick={handleOutlineClick}
                  onMouseDown={(e) => { e.stopPropagation(); handleMouseDown(e, "center", currentMask.id, 0); }}
                  style={{ cursor: "move" }} />
              ) : (
                <polygon points={pts.map(p => `${p.x},${p.y}`).join(" ")}
                  fill="rgba(59, 130, 246, 0.05)" stroke={HANDLE_COLOR} strokeWidth={2}
                  className="pointer-events-auto"
                  onClick={handleOutlineClick}
                  onMouseDown={(e) => { e.stopPropagation(); handleMouseDown(e, "center", currentMask.id, 0); }}
                  style={{ cursor: "move" }} />
              )}
              {/* Anchor points + bezier handles */}
              {pts.map((point, i) => (
                <g key={`point-${i}`}>
                  {point.handleIn && (
                    <>
                      <line x1={point.x} y1={point.y} x2={point.handleIn.x} y2={point.handleIn.y}
                        stroke={HANDLE_COLOR} strokeWidth={1.5} opacity={0.6} />
                      <circle cx={point.handleIn.x} cy={point.handleIn.y} r={5}
                        fill={HANDLE_COLOR} stroke="white" strokeWidth={1.5}
                        className="pointer-events-auto cursor-move"
                        onMouseDown={(e) => handleMouseDown(e, "bezierHandleIn", currentMask.id, i)} />
                    </>
                  )}
                  {point.handleOut && (
                    <>
                      <line x1={point.x} y1={point.y} x2={point.handleOut.x} y2={point.handleOut.y}
                        stroke={HANDLE_COLOR} strokeWidth={1.5} opacity={0.6} />
                      <circle cx={point.handleOut.x} cy={point.handleOut.y} r={5}
                        fill={HANDLE_COLOR} stroke="white" strokeWidth={1.5}
                        className="pointer-events-auto cursor-move"
                        onMouseDown={(e) => handleMouseDown(e, "bezierHandleOut", currentMask.id, i)} />
                    </>
                  )}
                  <circle cx={point.x} cy={point.y} r={ANCHOR_SIZE}
                    fill="#1e40af" stroke={HANDLE_COLOR} strokeWidth={2}
                    className="pointer-events-auto cursor-move"
                    onMouseDown={(e) => {
                      if (e.altKey && pts.length > 3) {
                        e.stopPropagation();
                        e.preventDefault();
                        const nextPts = pts.filter((_, idx) => idx !== i);
                        onMaskChange?.(currentMask.id, { points: nextPts });
                        return;
                      }
                      handleMouseDown(e, "polygonPoint", currentMask.id, i);
                    }}
                    style={{ cursor: "move" }}
                  >
                    <title>{pts.length > 3 ? "Drag to move (Alt-click to delete)" : "Drag to move"}</title>
                  </circle>
                </g>
              ))}
            </>
          );
        })() : (
          <>
            <rect x={rectX} y={rectY} width={rectW} height={rectH}
              fill="rgba(59, 130, 246, 0.05)" stroke={HANDLE_COLOR} strokeWidth={2}
              className="pointer-events-auto"
              onMouseDown={(e) => { e.stopPropagation(); handleMouseDown(e, "center", currentMask.id, 0); }}
              style={{ cursor: "move" }} />
            {[
              { x: rectX, y: rectY }, { x: rectX + rectW, y: rectY },
              { x: rectX + rectW, y: rectY + rectH }, { x: rectX, y: rectY + rectH },
            ].map((point, i) => {
              const cursors = ["nwse-resize", "nesw-resize", "nwse-resize", "nesw-resize"];
              return (
                <rect key={i} x={point.x - ANCHOR_SIZE / 2} y={point.y - ANCHOR_SIZE / 2}
                  width={ANCHOR_SIZE} height={ANCHOR_SIZE} fill="#1e40af" stroke={HANDLE_COLOR}
                  strokeWidth={2} rx={4} className="pointer-events-auto cursor-pointer"
                  onMouseDown={(e) => handleMouseDown(e, "rectCorner", currentMask.id, i)}
                  style={{ cursor: cursors[i] }} />
              );
            })}
            {[
              { x: rectX + rectW / 2, y: rectY }, { x: rectX + rectW, y: rectY + rectH / 2 },
              { x: rectX + rectW / 2, y: rectY + rectH }, { x: rectX, y: rectY + rectH / 2 },
            ].map((point, i) => {
              const cursors = ["ns-resize", "ew-resize", "ns-resize", "ew-resize"];
              return (
                <rect key={`edge-${i}`} x={point.x - ANCHOR_SIZE / 2} y={point.y - ANCHOR_SIZE / 2}
                  width={ANCHOR_SIZE} height={ANCHOR_SIZE} fill="#1e40af" stroke={HANDLE_COLOR}
                  strokeWidth={2} rx={4} className="pointer-events-auto cursor-pointer"
                  onMouseDown={(e) => handleMouseDown(e, "rectEdge", currentMask.id, i)}
                  style={{ cursor: cursors[i] }} />
              );
            })}
          </>
        )}

        {/* Center handle (invisible — drag the mask shape itself to move) */}
        <rect x={cx - CENTER_SIZE / 2} y={cy - CENTER_SIZE / 2} width={CENTER_SIZE} height={CENTER_SIZE}
          fill="transparent" stroke="none"
          className="pointer-events-auto cursor-move"
          onMouseDown={(e) => handleMouseDown(e, "center", currentMask.id)}
          style={{ cursor: "move" }} />

        {/* Resize handle (oval only) */}
        {isOval && (
          <>
            <line x1={cx} y1={cy} x2={cx + rx} y2={cy - ry * 0.5}
              stroke={HANDLE_COLOR} strokeWidth={2} strokeDasharray="4 4" opacity={0.8} />
            <circle cx={cx + rx} cy={cy - ry * 0.5} r={MASK_HANDLE_SIZE / 2}
              fill={HANDLE_COLOR} stroke="white" strokeWidth={2}
              className="pointer-events-auto cursor-pointer"
              onMouseDown={(e) => handleMouseDown(e, "handle", currentMask.id)}
              style={{ cursor: "nwse-resize" }} />
          </>
        )}

        {/* Feather handle (oval only) */}
        {isOval && feather > 0 && (
          <>
            <line x1={cx + rx} y1={cy - ry} x2={cx + featherRx} y2={cy - featherRy}
              stroke={FEATHER_COLOR} strokeWidth={2} strokeDasharray="4 4" opacity={0.8} />
            <circle cx={cx + featherRx} cy={cy + featherRy} r={MASK_HANDLE_SIZE / 2}
              fill={FEATHER_COLOR} stroke="white" strokeWidth={2}
              className="pointer-events-auto cursor-pointer"
              onMouseDown={(e) => handleMouseDown(e, "feather", currentMask.id)}
              style={{ cursor: "nwse-resize" }} />
          </>
        )}

        {/* Expansion handle (oval only) */}
        {isOval && (
          <>
            <line x1={cx + (currentMask.radiusX || canvasWidth * 0.3)} y1={cy} x2={cx + rx} y2={cy}
              stroke={EXPANSION_COLOR} strokeWidth={2} strokeDasharray="4 4" opacity={0.8} />
            <circle cx={cx + rx} cy={cy} r={MASK_HANDLE_SIZE / 2}
              fill={EXPANSION_COLOR} stroke="white" strokeWidth={2}
              className="pointer-events-auto cursor-pointer"
              onMouseDown={(e) => handleMouseDown(e, "expansion", currentMask.id)}
              style={{ cursor: "ew-resize" }} />
          </>
        )}

        {/* Rotation handle */}
        {(() => {
          const rotCenter = isCustom && currentMask.points && currentMask.points.length > 0
            ? { x: cx, y: cy }
            : isOval
            ? { x: cx, y: cy }
            : { x: rectX + rectW / 2, y: rectY + rectH / 2 };
          const rotTopY = isCustom && currentMask.points && currentMask.points.length > 0
            ? Math.min(...currentMask.points.map((p) => p.y))
            : isOval
            ? cy - ry
            : rectY;
          const handleY = rotTopY - 24;
          return (
            <g className="pointer-events-auto">
              <line
                x1={rotCenter.x}
                y1={rotTopY}
                x2={rotCenter.x}
                y2={handleY}
                stroke={HANDLE_COLOR}
                strokeWidth={1.5}
                strokeDasharray="3 3"
              />
              <circle
                cx={rotCenter.x}
                cy={handleY}
                r={MASK_HANDLE_SIZE / 2}
                fill="#2563eb"
                stroke="white"
                strokeWidth={2}
                style={{ cursor: "grab" }}
                onMouseDown={(e) => handleMouseDown(e, "rotation", currentMask.id)}
              >
                <title>Drag to rotate mask</title>
              </circle>
            </g>
          );
        })()}
        {/* Intelligent prompt points */}
        {currentMask.promptPoints?.map((p, idx) => (
          <g key={`prompt-${idx}`} className="pointer-events-none">
            <circle
              cx={p.x}
              cy={p.y}
              r={7}
              fill={p.positive ? "#10b981" : "#ef4444"}
              stroke="white"
              strokeWidth={1.5}
            />
            <text
              x={p.x}
              y={p.y + 3.5}
              textAnchor="middle"
              fill="white"
              fontSize={10}
              fontWeight="bold"
            >
              {p.positive ? "+" : "−"}
            </text>
          </g>
        ))}
      </g>
    );
  };

  return (
    <svg
      ref={svgRef}
      data-mask-overlay="true"
      className="absolute inset-0 mask-overlay-svg"
      style={{
        width: "100%",
        height: "100%",
        overflow: "hidden",
        pointerEvents: currentMask?.maskAssetId ? "auto" : "none",
        cursor: currentMask?.maskAssetId ? "crosshair" : "default",
      }}
      viewBox={`0 0 ${canvasWidth} ${canvasHeight}`}
      onClick={(e) => {
        e.stopPropagation();
        if (currentMask && currentMask.maskAssetId) {
          const mouse = getMousePos(e);
          const positive = !e.altKey;
          const nextPrompts = [...(currentMask.promptPoints || []), { x: mouse.x, y: mouse.y, positive }];
          onMaskChange?.(currentMask.id, { promptPoints: nextPrompts });
        }
      }}
      onMouseDown={(e) => e.stopPropagation()}
    >
      <defs>
        <marker id="arrowhead" markerWidth="10" markerHeight="7" refX="9" refY="3.5" orient="auto">
          <polygon points="0 0, 10 3.5, 0 7" fill={HANDLE_COLOR} />
        </marker>
      </defs>

      {/* Inactive masks (dimmed, click to select) */}
      {allMasks.map(m => renderInactiveMask(m))}

      {/* Active mask with full handles */}
      {renderActiveMask()}
    </svg>
  );
};

export default MaskOverlay;
