export interface MaskDragPoint {
  x: number;
  y: number;
}

type MaskPoint = MaskDragPoint & { handleIn?: MaskDragPoint; handleOut?: MaskDragPoint };

/** Move the complete curve, including its absolute control points. */
export function translateMaskPoints(points: readonly MaskPoint[], dx: number, dy: number): MaskPoint[] {
  const move = (p: MaskDragPoint) => ({ x: p.x + dx, y: p.y + dy });
  return points.map(p => ({ ...p, ...move(p),
    ...(p.handleIn ? { handleIn: move(p.handleIn) } : {}),
    ...(p.handleOut ? { handleOut: move(p.handleOut) } : {}),
  }));
}

/** Calculate every draft from the original pointer-down position. */
export function maskDragRectangle(anchor: MaskDragPoint, current: MaskDragPoint) {
  return {
    x: Math.min(anchor.x, current.x),
    y: Math.min(anchor.y, current.y),
    w: Math.abs(current.x - anchor.x),
    h: Math.abs(current.y - anchor.y),
  };
}
