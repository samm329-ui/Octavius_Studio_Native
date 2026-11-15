import React from "react";
import type { CurveGraphProps } from "./types";

export const CurveGraph: React.FC<CurveGraphProps> = ({ 
  points: pointsProp, 
  strokeColor = "white",
  onAddPoint, 
  onClear,
  onRemovePoint,
  onMovePoint,
  onDragEnd,
  height = 80,
  showCenterLine = false,
  isIdentityDiagonal = false,
  xAxisLabel,
  yAxisLabel,
}) => {
  const points = Array.isArray(pointsProp) ? pointsProp : [];
  const containerRef = React.useRef<HTMLDivElement>(null);
  const [dimensions, setDimensions] = React.useState({ width: 255, height: 255 });
  const [dragging, setDragging] = React.useState<number | null>(null);
  // True for one click right after a drag ends — suppresses the point-add
  // that would otherwise fire on the tail of the same gesture.
  const justDraggedRef = React.useRef(false);
  
  // Measure container dimensions
  React.useEffect(() => {
    if (containerRef.current) {
      const rect = containerRef.current.getBoundingClientRect();
      setDimensions({ width: rect.width, height: rect.height });
    }
  }, []);
   
  const getPointAtPosition = (clientX: number, clientY: number, rect: DOMRect) => {
    const x = ((clientX - rect.left) / rect.width) * 255;
    const y = 255 - ((clientY - rect.top) / rect.height) * 255;
    const hitRadius = 15;
    let best = -1;
    let bestDist = Infinity;
    for (let i = 0; i < points.length; i++) {
      const p = points[i];
      const dx = p.x - x;
      const dy = p.y - y;
      const dist = Math.sqrt(dx * dx + dy * dy);
      if (dist < hitRadius && dist < bestDist) {
        bestDist = dist;
        best = i;
      }
    }
    return best;
  };
  
  const handleMouseMove = (e: React.MouseEvent) => {
    if (dragging === null || !onMovePoint) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const x = Math.max(0, Math.min(255, Math.round(((e.clientX - rect.left) / rect.width) * 255)));
    const y = Math.max(0, Math.min(255, Math.round(255 - ((e.clientY - rect.top) / rect.height) * 255)));
    onMovePoint(dragging, x, y);
  };
  
  const handleClick = (e: React.MouseEvent) => {
    e.stopPropagation();
    if (justDraggedRef.current) {
      justDraggedRef.current = false;
      return;
    }
    if (dragging !== null) {
      return;
    }
    const rect = e.currentTarget.getBoundingClientRect();
    const clickX = e.clientX - rect.left;
    const clickY = e.clientY - rect.top;
    const width = rect.width;
    const height = rect.height;
    
    let x = Math.round((clickX / width) * 255);
    let y = Math.round(255 - (clickY / height) * 255);
    
    x = Math.max(0, Math.min(255, x));
    y = Math.max(0, Math.min(255, y));
    
    if (onAddPoint) {
      onAddPoint(x, y);
    }
  };

  // Keep mapping from sorted position → original index so dragging the
  // visual point edits the correct entry in the unsorted `points` array.
  const sortedWithIndex = points
    .map((p, originalIdx) => ({ p, originalIdx }))
    .sort((a, b) => a.p.x - b.p.x);
  const sortedPoints = sortedWithIndex.map((x) => x.p);
  
  return (
    <div 
      ref={containerRef}
      className="relative bg-black border border-border/40 rounded cursor-crosshair overflow-hidden select-none"
      style={{ height }}
      onClick={handleClick}
      onMouseMove={handleMouseMove}
      onMouseUp={() => {
        const prevDragging = dragging;
        justDraggedRef.current = prevDragging !== null;
        setDragging(null);
        // Deferred sync - only update global params when drag ends for smooth performance
        if (prevDragging !== null && onDragEnd) {
          const point = points[prevDragging];
          if (point) onDragEnd(prevDragging, point.x, point.y);
        }
      }}
      onMouseLeave={() => {
        const prevDragging = dragging;
        justDraggedRef.current = prevDragging !== null;
        setDragging(null);
        // Sync on mouse leave too
        if (prevDragging !== null && onDragEnd) {
          const point = points[prevDragging];
          if (point) onDragEnd(prevDragging, point.x, point.y);
        }
      }}
    >
      <svg className="absolute inset-0 w-full h-full pointer-events-none" style={{ width: '100%', height: '100%' }} viewBox="0 0 255 255" preserveAspectRatio="none">
        {/* Graph paper grid - vertical lines */}
        {[0, 51, 102, 153, 204, 255].map(x => (
          <line key={`v${x}`} x1={x} y1="0" x2={x} y2="255" stroke="white" strokeWidth="0.3" opacity="0.08" />
        ))}
        {/* Graph paper grid - horizontal lines */}
        {[0, 51, 102, 153, 204, 255].map(y => (
          <line key={`h${y}`} x1="0" y1={y} x2="255" y2={y} stroke="white" strokeWidth="0.3" opacity="0.08" />
        ))}
        {/* Center line (dashed) */}
        {showCenterLine && <line x1="0" y1="128" x2="255" y2="128" stroke="white" strokeWidth="0.5" opacity="0.4" strokeDasharray="3 3" />}
        {/* Identity line (solid horizontal) */}
        <line x1="0" y1="128" x2="255" y2="128" stroke="white" strokeWidth="0.5" opacity="0.3" />
        {/* The Curve */}
        <path
          d={(() => {
            // Diagonal is the identity f(x)=x: black (0,0) → white (255,255).
            // Shadows (left) → midtones → highlights (right). Anchored at the
            // corners so a point added on the diagonal does NOT collapse the
            // curve to a flat horizontal — it stays diagonal until you move it.
            const defaultPath = isIdentityDiagonal ? "M 0 255 L 255 0" : "M 0 128 L 255 128";
            if (sortedPoints.length === 0) return defaultPath;
            const startVal = isIdentityDiagonal ? 0 : 128;
            const endVal = isIdentityDiagonal ? 255 : 128;
            const anchors = [{ x: 0, y: startVal }, ...sortedPoints, { x: 255, y: endVal }] as { x: number; y: number }[];
            const filtered: { x: number; y: number }[] = [];
            for (const a of anchors) {
              if (filtered.length === 0 || a.x !== filtered[filtered.length - 1].x || a.y !== filtered[filtered.length - 1].y) {
                filtered.push(a);
              }
            }
            let d = `M 0 ${255 - filtered[0].y}`;
            for (let i = 1; i < filtered.length; i++) {
              d += ` L ${filtered[i].x} ${255 - filtered[i].y}`;
            }
            return d;
          })()}
          fill="none"
          stroke={strokeColor}
          strokeWidth="1.5"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </svg>
      {/* Control Points */}
      {sortedWithIndex.map(({ p, originalIdx }) => {
        const clampedX = Math.max(0, Math.min(255, p.x));
        const clampedY = Math.max(0, Math.min(255, p.y));
        // Use percentage to ensure points are always visible
        const percentX = (clampedX / 255) * 100;
        const percentY = (1 - clampedY / 255) * 100;
        return (
          <div
            key={`point-${originalIdx}`}
            className="absolute w-3 h-3 bg-white rounded-full transform -translate-x-1/2 -translate-y-1/2 cursor-move hover:scale-125 z-20 border border-gray-300 shadow-sm"
            style={{ left: `${percentX}%`, top: `${percentY}%` }}
            onMouseDown={(e) => {
              e.stopPropagation();
              // Use closest-point hit test so overlapping/close points
              // select the one actually under the cursor.
              const rect = containerRef.current?.getBoundingClientRect();
              if (rect) {
                const hit = getPointAtPosition(e.clientX, e.clientY, rect);
                setDragging(hit !== -1 ? hit : originalIdx);
              } else {
                setDragging(originalIdx);
              }
            }}
            onDoubleClick={(e) => {
              e.stopPropagation();
              onRemovePoint?.(originalIdx);
            }}
            onContextMenu={(e) => {
              e.preventDefault();
              e.stopPropagation();
              onRemovePoint?.(originalIdx);
            }}
          />
        );
      })}
    </div>
  );
};

// Wrap with React.memo for performance optimization - prevents unnecessary re-renders during drag
export const MemoizedCurveGraph = React.memo(CurveGraph);
