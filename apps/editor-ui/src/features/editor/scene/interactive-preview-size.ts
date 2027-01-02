/** Bound the readback used only while a WebView editing tool owns the monitor. */
export function interactivePreviewSize(width: number, height: number): [number, number] {
  if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) return [16, 16];
  const scale = Math.min(1, 960 / width, 540 / height);
  return [Math.max(16, Math.round(width * scale)), Math.max(16, Math.round(height * scale))];
}
