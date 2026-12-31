import { SAFE_ZONE_STYLES } from "./use-guide-geometry";
import type { useGuideGeometry } from "./use-guide-geometry";
import { centerCrossLines, thirdsLines } from "./guide-geometry";
import type { CompositionSpace, PreviewGuideState } from "./types";
import type { MonitorGridMode } from "../monitor-grid";

type Color = [number, number, number, number];
export type NativeOverlayShape =
  | { kind: "line"; points: [number, number, number, number]; width: number; color: Color; dash?: [number, number] }
  | { kind: "rect"; rect: [number, number, number, number]; color: Color }
  | { kind: "circle"; center: [number, number]; radius: number; color: Color }
  | { kind: "ring"; center: [number, number]; radius: number; width: number; color: Color };
type Geometry = ReturnType<typeof useGuideGeometry>;
export type NativeOverlay = { canvas: [number, number]; shapes: NativeOverlayShape[] };

function color(value: string, opacity = 1): Color {
  const hex = /^#([0-9a-f]{6}|[0-9a-f]{8})$/i.exec(value.trim());
  if (hex) {
    const n = hex[1];
    return [parseInt(n.slice(0, 2), 16) / 255, parseInt(n.slice(2, 4), 16) / 255,
      parseInt(n.slice(4, 6), 16) / 255, (n.length === 8 ? parseInt(n.slice(6, 8), 16) / 255 : 1) * opacity];
  }
  const rgb = /^rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)(?:\s*,\s*([\d.]+))?\s*\)$/i.exec(value.trim());
  if (rgb) return [Number(rgb[1]) / 255, Number(rgb[2]) / 255, Number(rgb[3]) / 255, Number(rgb[4] ?? 1) * opacity];
  return [1, 1, 1, opacity];
}

/** Uses the same project-space guide geometry as the editor's SVG guide layer. */
export function buildNativeOverlay(canvas: CompositionSpace, grid: MonitorGridMode, guides: PreviewGuideState | null,
  geometry: Geometry, zoom: number): NativeOverlay | null {
  if (canvas.width <= 0 || canvas.height <= 0 || !Number.isFinite(zoom) || zoom <= 0) return null;
  const { width: w, height: h } = canvas;
  const shapes: NativeOverlayShape[] = [];
  const px = 1 / zoom;
  const line = (x1: number, y1: number, x2: number, y2: number, c: Color, width = px, dash?: [number, number]) =>
    shapes.push({ kind: "line", points: [x1, y1, x2, y2], width, color: c, ...(dash ? { dash } : {}) });
  const outline = (x: number, y: number, rw: number, rh: number, c: Color, dash?: [number, number]) => {
    line(x, y, x + rw, y, c, px, dash); line(x + rw, y, x + rw, y + rh, c, px, dash);
    line(x + rw, y + rh, x, y + rh, c, px, dash); line(x, y + rh, x, y, c, px, dash);
  };
  const gridColor: Color = [1, 1, 1, grid === "center" ? 0.065 : 0.05];
  if (grid === "thirds" || grid === "center") {
    const frame = { x: 0, y: 0, width: w, height: h };
    for (const l of grid === "thirds" ? thirdsLines(frame) : centerCrossLines(frame))
      line(l.x1, l.y1, l.x2, l.y2, gridColor);
  } else if (grid === "grid") {
    // Match the editor's 48 CSS-pixel reference spacing, with a bounded vertex count.
    const step = 48 * px * Math.max(1, Math.ceil(Math.max(w, h) / (96 * 48 * px)));
    for (let x = step; x < w; x += step) line(x, 0, x, h, [1, 1, 1, 0.03]);
    for (let y = step; y < h; y += step) line(0, y, w, y, [1, 1, 1, 0.03]);
  }
  if (guides?.visible && geometry) {
    const f = geometry.activeFrame;
    if (guides.aspectRatio.enabled && geometry.maskPath) {
      const c: Color = [0, 0, 0, Math.max(0, Math.min(1, geometry.maskOpacity))];
      const rect = (x: number, y: number, rw: number, rh: number) => {
        if (rw > 0 && rh > 0) shapes.push({ kind: "rect", rect: [x, y, rw, rh], color: c });
      };
      rect(0, 0, w, f.y); rect(0, f.y + f.height, w, h - f.y - f.height);
      rect(0, f.y, f.x, f.height); rect(f.x + f.width, f.y, w - f.x - f.width, f.height);
      if (geometry.aspectBorder) outline(f.x, f.y, f.width, f.height, [1, 1, 1, 0.75]);
    }
    for (const { kind, rect } of geometry.safeRects) {
      const style = SAFE_ZONE_STYLES[kind];
      const [on, off] = style.dash.split(" ").map(Number);
      outline(rect.x, rect.y, rect.w, rect.h, color(style.stroke, geometry.safeOpacity), [on * px, off * px]);
    }
    const c = color(geometry.composition.color, geometry.composition.opacity);
    for (const l of geometry.compLines) line(l.x1, l.y1, l.x2, l.y2, c, geometry.composition.lineWidth * px);
    if (geometry.centerDot) shapes.push({ kind: "circle", center: [geometry.centerDot.x, geometry.centerDot.y], radius: 3, color: c });
  }
  return shapes.length ? { canvas: [w, h], shapes } : null;
}

