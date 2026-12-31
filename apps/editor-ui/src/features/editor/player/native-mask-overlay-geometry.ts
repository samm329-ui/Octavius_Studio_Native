import type { NativeOverlay, NativeOverlayShape } from "../scene/guides/native-overlay-geometry";

type Color = [number, number, number, number];

function paint(value: string, alpha: number): Color | null {
  if (value === "none" || value === "transparent" || alpha <= 0) return null;
  const match = /^rgba?\(([^)]+)\)$/.exec(value);
  if (!match) return null;
  const parts = match[1].split(",").map(Number);
  if (parts.length < 3 || parts.some(v => !Number.isFinite(v))) return null;
  return [parts[0] / 255, parts[1] / 255, parts[2] / 255, (parts[3] ?? 1) * alpha];
}

/** Translate the editor's own SVG geometry into the presentation-only GPU pass.
 * The hidden SVG remains the single source of handle geometry and hit targets. */
export function readNativeMaskGeometry(root: SVGSVGElement, width: number, height: number): NativeOverlay | null {
  const rootMatrix = root.getScreenCTM();
  if (!rootMatrix || width <= 0 || height <= 0) return null;
  const inverse = rootMatrix.inverse();
  const shapes: NativeOverlayShape[] = [];
  for (const node of root.querySelectorAll<SVGGeometryElement>("path,polygon,polyline,line,rect,circle,ellipse")) {
    if (node.closest("defs,[data-editor-chrome]")) continue;
    const matrix = node.getScreenCTM();
    if (!matrix) continue;
    const transform = inverse.multiply(matrix);
    const style = getComputedStyle(node);
    if (style.display === "none" || style.visibility === "hidden") continue;
    let opacity = Number(style.opacity || 1);
    for (let parent: Element | null = node.parentElement; parent && parent !== root; parent = parent.parentElement) {
      opacity *= Number(getComputedStyle(parent).opacity || 1);
    }
    const fill = paint(style.fill, opacity * Number(style.fillOpacity || 1));
    const stroke = paint(style.stroke, opacity * Number(style.strokeOpacity || 1));
    const point = (x: number, y: number): [number, number] => {
      const p = new DOMPoint(x, y).matrixTransform(transform);
      return [p.x, p.y];
    };
    const axisAligned = Math.abs(transform.b) < 1e-6 && Math.abs(transform.c) < 1e-6;
    const uniform = Math.abs(Math.abs(transform.a) - Math.abs(transform.d)) < 1e-5;
    if (fill && node instanceof SVGRectElement && axisAligned) {
      const [x, y] = point(node.x.baseVal.value, node.y.baseVal.value);
      const [r, b] = point(node.x.baseVal.value + node.width.baseVal.value, node.y.baseVal.value + node.height.baseVal.value);
      shapes.push({ kind: "rect", rect: [Math.min(x, r), Math.min(y, b), Math.abs(r - x), Math.abs(b - y)], color: fill });
    } else if (fill && node instanceof SVGCircleElement && axisAligned && uniform) {
      shapes.push({ kind: "circle", center: point(node.cx.baseVal.value, node.cy.baseVal.value), radius: node.r.baseVal.value * Math.abs(transform.a), color: fill });
    }
    if (!stroke) continue;
    if (node instanceof SVGCircleElement && axisAligned && uniform) {
      shapes.push({ kind: "ring", center: point(node.cx.baseVal.value, node.cy.baseVal.value),
        radius: node.r.baseVal.value * Math.abs(transform.a),
        width: (parseFloat(style.strokeWidth) || 1) * Math.abs(transform.a), color: stroke });
      continue;
    }
    const length = node.getTotalLength();
    if (!Number.isFinite(length) || length <= 0) continue;
    const scale = Math.sqrt(Math.abs(transform.a * transform.d - transform.b * transform.c));
    const strokeWidth = (parseFloat(style.strokeWidth) || 1) * scale;
    const dashParts = style.strokeDasharray.split(/[ ,]+/).map(parseFloat);
    const dash: [number, number] | undefined = dashParts.length >= 2 && dashParts[0] > 0 && dashParts[1] > 0
      ? [dashParts[0] * scale, dashParts[1] * scale] : undefined;
    const addLine = (a: [number, number], b: [number, number]) => {
      if (shapes.length < 2048) shapes.push({ kind: "line", points: [...a, ...b], width: strokeWidth, color: stroke, ...(dash ? { dash } : {}) });
    };
    if (node instanceof SVGRectElement) {
      const x = node.x.baseVal.value, y = node.y.baseVal.value, w = node.width.baseVal.value, h = node.height.baseVal.value;
      const corners = [point(x, y), point(x + w, y), point(x + w, y + h), point(x, y + h)];
      corners.forEach((p, i) => addLine(p, corners[(i + 1) % 4]));
      continue;
    }
    if (node instanceof SVGPolygonElement || node instanceof SVGPolylineElement) {
      const points = Array.from({ length: node.points.numberOfItems }, (_, i) => {
        const p = node.points.getItem(i); return point(p.x, p.y);
      });
      for (let i = 1; i < points.length; i++) addLine(points[i - 1], points[i]);
      if (node instanceof SVGPolygonElement && points.length > 1) addLine(points[points.length - 1], points[0]);
      continue;
    }
    const segments = node instanceof SVGLineElement ? 1 : Math.min(96, Math.max(8, Math.ceil(length / 8)));
    let last = node.getPointAtLength(0);
    for (let i = 1; i <= segments && shapes.length < 2048; i++) {
      const next = node.getPointAtLength(length * i / segments);
      const a = point(last.x, last.y), b = point(next.x, next.y);
      addLine(a, b);
      last = next;
    }
  }
  return shapes.length ? { canvas: [width, height], shapes: shapes.slice(0, 2048) } : null;
}

/** Hit test the same SVG elements that own the existing React edit handlers. */
export function maskHitTarget(root: SVGSVGElement, clientX: number, clientY: number): Element {
  const nodes = Array.from(root.querySelectorAll<SVGGeometryElement>("path,polygon,polyline,line,rect,circle,ellipse"));
  // Handles can be only a few screen pixels wide when a 4K canvas is fitted
  // into the monitor. Prefer the nearest visible handle within a screen-space
  // tolerance before testing the much larger mask interior.
  let nearest: Element | null = null;
  let nearestDistance = Infinity;
  for (const node of nodes) {
    if (!(node instanceof SVGCircleElement || node instanceof SVGRectElement) ||
        !node.closest(".pointer-events-auto") || node.closest("defs,[data-editor-chrome],.pointer-events-none")) continue;
    const style = getComputedStyle(node);
    if (style.display === "none" || style.visibility === "hidden") continue;
    const box = node.getBoundingClientRect();
    if (box.width <= 0 || box.height <= 0 || box.width > 32 || box.height > 32) continue;
    const dx = Math.max(box.left - clientX, 0, clientX - box.right);
    const dy = Math.max(box.top - clientY, 0, clientY - box.bottom);
    const distance = Math.hypot(dx, dy);
    const centerDistance = Math.hypot(clientX - (box.left + box.right) / 2, clientY - (box.top + box.bottom) / 2);
    const score = distance * 1000 + centerDistance;
    if (distance <= 6 && score < nearestDistance) { nearest = node; nearestDistance = score; }
  }
  if (nearest) return nearest;
  for (let i = nodes.length - 1; i >= 0; i--) {
    const node = nodes[i];
    if (node.closest("defs,.pointer-events-none")) continue;
    const style = getComputedStyle(node);
    if (style.display === "none" || style.visibility === "hidden") continue;
    const matrix = node.getScreenCTM();
    if (!matrix) continue;
    const p = new DOMPoint(clientX, clientY).matrixTransform(matrix.inverse());
    if ((style.fill !== "none" && node.isPointInFill(p)) || (style.stroke !== "none" && node.isPointInStroke(p))) return node;
  }
  return root;
}
