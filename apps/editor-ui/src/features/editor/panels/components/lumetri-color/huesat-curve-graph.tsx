import React from "react";
import type { HueSatCurveGraphProps } from "./types";

export const HueSatCurveGraph: React.FC<HueSatCurveGraphProps> = ({ 
  points: pointsProp, 
  strokeColor = "#22c55e",
  onAddPoint, 
  onClear,
  onRemovePoint,
  onMovePoint,
  onDragEnd,
  height = 180,
  curveType = 'hueVsSat'
}) => {
  const points = Array.isArray(pointsProp) ? pointsProp : [];
  const [dragging, setDragging] = React.useState<number | null>(null);
  // True for one click right after a drag ends — suppresses the point-add
  // that would otherwise fire on the tail of the same gesture.
  const justDraggedRef = React.useRef(false);
  const [hoverX, setHoverX] = React.useState<number>(128);
  const [hoverY, setHoverY] = React.useState<number>(128);
  const [isHovering, setIsHovering] = React.useState(false);

  const handleHoverMove = (e: React.MouseEvent) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const x = Math.round(((e.clientX - rect.left) / rect.width) * 255);
    const y = Math.round(255 - ((e.clientY - rect.top - 8) / (rect.height - 8)) * 255);
    const clampedX = Math.max(0, Math.min(255, x));
    const clampedY = Math.max(0, Math.min(255, y));
    setHoverX(clampedX);
    setHoverY(clampedY);
    setIsHovering(true);
  };
  
  const handleMouseLeave = () => {
    setIsHovering(false);
  };
  
  const handleClick = (e: React.MouseEvent) => {
    if (justDraggedRef.current) {
      justDraggedRef.current = false;
      return;
    }
    const rect = e.currentTarget.getBoundingClientRect();
    const clickX = e.clientX - rect.left;
    const clickY = e.clientY - rect.top;
    const width = rect.width;
    const heightVal = rect.height;
    
    const x = Math.round((clickX / width) * 255);
    const y = Math.round(255 - (clickY / heightVal) * 255);
    const clampedX = Math.max(0, Math.min(255, x));
    const clampedY = Math.max(0, Math.min(255, y));
    
    onAddPoint(clampedX, clampedY);
  };
  
  const handleMouseMove = (e: React.MouseEvent) => {
    if (dragging === null || !onMovePoint) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const x = Math.max(0, Math.min(255, Math.round(((e.clientX - rect.left) / rect.width) * 255)));
    const y = Math.max(0, Math.min(255, Math.round(255 - ((e.clientY - rect.top) / rect.height) * 255)));
    onMovePoint(dragging, x, y);
  };
  
  const sortedPoints = [...points].sort((a, b) => a.x - b.x);
  
  const centerLineY = 128;
  const colorStripHeight = 8;
  const graphHeight = height - colorStripHeight;
  
  const getAxisLabels = (type: string): { top: string; bottom: string } => {
    switch (type) {
      case 'hueVsSat': return { top: '+Sat', bottom: '-Sat' };
      case 'hueVsHue': return { top: '+Hue', bottom: '-Hue' };
      case 'hueVsLuma': return { top: '+Luma', bottom: '-Luma' };
      case 'lumaVsSat': return { top: '+Sat', bottom: '-Sat' };
      case 'satVsSat': return { top: '+Sat', bottom: '-Sat' };
      default: return { top: '+', bottom: '-' };
    }
  };

  const axisLabels = getAxisLabels(curveType);

  return (
    <div 
      className="relative bg-muted/20 border border-border/40 rounded cursor-crosshair overflow-hidden"
      style={{ height }}
      onClick={handleClick}
      onMouseMove={(e) => { handleHoverMove(e); handleMouseMove(e); }}
      onMouseUp={() => {
        const prevDragging = dragging;
        justDraggedRef.current = prevDragging !== null;
        setDragging(null);
        if (prevDragging !== null && onDragEnd) {
          const point = points[prevDragging];
          if (point) onDragEnd(prevDragging, point.x, point.y);
        }
      }}
      onMouseLeave={() => {
        const prevDragging = dragging;
        justDraggedRef.current = prevDragging !== null;
        setDragging(null);
        handleMouseLeave();
        if (prevDragging !== null && onDragEnd) {
          const point = points[prevDragging];
          if (point) onDragEnd(prevDragging, point.x, point.y);
        }
      }}
    >
      <svg className="absolute inset-0 w-full pointer-events-none" style={{ height: graphHeight }} viewBox="0 0 255 255" preserveAspectRatio="none">
        <defs>
          <linearGradient id="rainbowGradient" x1="0%" y1="0%" x2="100%" y2="0%">
            <stop offset="0%" stopColor="#ff0000" />
            <stop offset="16.67%" stopColor="#ffff00" />
            <stop offset="33.33%" stopColor="#00ff00" />
            <stop offset="50%" stopColor="#00ffff" />
            <stop offset="66.67%" stopColor="#0000ff" />
            <stop offset="83.33%" stopColor="#ff00ff" />
            <stop offset="100%" stopColor="#ff0000" />
          </linearGradient>
          <linearGradient id="lumaGradient" x1="0%" y1="0%" x2="100%" y2="0%">
            <stop offset="0%" stopColor="#000000" />
            <stop offset="50%" stopColor="#808080" />
            <stop offset="100%" stopColor="#ffffff" />
          </linearGradient>
          <linearGradient id="satGradient" x1="0%" y1="0%" x2="100%" y2="0%">
            <stop offset="0%" stopColor="#808080" />
            <stop offset="100%" stopColor="#ff8800" />
          </linearGradient>
        </defs>
        <rect x="0" y="0" width="255" height="255" fill="#0a0a0a" />
        <line x1="0" y1="128" x2="255" y2="128" stroke="white" strokeWidth="1" opacity="0.3" />
        
        <line x1="0" y1="0" x2="255" y2="0" stroke="#333" strokeWidth="0.5" />
        <line x1="0" y1="32" x2="255" y2="32" stroke="#222" strokeWidth="0.3" />
        <line x1="0" y1="64" x2="255" y2="64" stroke="#333" strokeWidth="0.5" />
        <line x1="0" y1="96" x2="255" y2="96" stroke="#222" strokeWidth="0.3" />
        {isHovering && (
          <line x1={hoverX} y1="0" x2={hoverX} y2="255" stroke="white" strokeWidth="1" opacity="0.6" />
        )}
        <line x1="0" y1="160" x2="255" y2="160" stroke="#222" strokeWidth="0.3" />
        <line x1="0" y1="192" x2="255" y2="192" stroke="#333" strokeWidth="0.5" />
        <line x1="0" y1="224" x2="255" y2="224" stroke="#222" strokeWidth="0.3" />
        <line x1="0" y1="255" x2="255" y2="255" stroke="#333" strokeWidth="0.5" />
        
        <line x1="0" y1="0" x2="0" y2="255" stroke="#333" strokeWidth="0.5" />
        <line x1="32" y1="0" x2="32" y2="255" stroke="#222" strokeWidth="0.3" />
        <line x1="64" y1="0" x2="64" y2="255" stroke="#333" strokeWidth="0.5" />
        <line x1="96" y1="0" x2="96" y2="255" stroke="#222" strokeWidth="0.3" />
        <line x1="128" y1="0" x2="128" y2="255" stroke="#333" strokeWidth="0.5" />
        <line x1="160" y1="0" x2="160" y2="255" stroke="#222" strokeWidth="0.3" />
        <line x1="192" y1="0" x2="192" y2="255" stroke="#333" strokeWidth="0.5" />
        <line x1="224" y1="0" x2="224" y2="255" stroke="#222" strokeWidth="0.3" />
        <line x1="255" y1="0" x2="255" y2="255" stroke="#333" strokeWidth="0.5" />
        
        <text x="2" y="10" fill="#666" fontSize="6">{axisLabels.top}</text>
        <text x="2" y="256" fill="#666" fontSize="6">{axisLabels.bottom}</text>
        
        {(() => {
          if (sortedPoints.length === 0) {
            return <rect x="0" y={centerLineY - 1} width="255" height="2" fill="url(#rainbowGradient)" opacity="0.6" />;
          }
          let d = `M 0 ${centerLineY} `;
          for (let i = 0; i < sortedPoints.length; i++) {
            d += `L ${sortedPoints[i].x} ${255 - sortedPoints[i].y} `;
          }
          d += `L 255 ${centerLineY}`;
          return <path d={d} fill="none" stroke="url(#rainbowGradient)" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />;
        })()}
      </svg>
      
      {sortedPoints.map((p) => {
        const originalIndex = points.indexOf(p);
        return (
          <div
            key={`point-${originalIndex}`}
            className="absolute w-2 h-2 bg-white rounded-full transform -translate-x-1/2 -translate-y-1/2 cursor-move hover:scale-110 z-20"
            style={{ left: `${(p.x / 255) * 100}%`, top: `${(1 - p.y / 255) * 100}%` }}
            onMouseDown={(e) => {
              e.stopPropagation();
              setDragging(originalIndex);
            }}
            onDoubleClick={(e) => {
              e.stopPropagation();
              onRemovePoint(originalIndex);
            }}
          />
        );
      })}
    </div>
  );
};

// Wrap with React.memo for performance optimization
export const MemoizedHueSatCurveGraph = React.memo(HueSatCurveGraph);
