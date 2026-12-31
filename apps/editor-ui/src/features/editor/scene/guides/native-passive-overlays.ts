import { useEffect, useMemo, useRef } from "react";
import { invokeNative } from "../../bridge/native-invoke";
import { refreshNativePreviewNow } from "../../player/native-preview-scrub";
import { useGuideGeometry } from "./use-guide-geometry";
import { buildNativeOverlay, type NativeOverlay } from "./native-overlay-geometry";
import type { CompositionSpace, PreviewGuideState } from "./types";
import type { MonitorGridMode } from "../monitor-grid";

// Keep one IPC call in flight and retain only the newest pending geometry.
let pending: NativeOverlay | null | undefined;
let sending: Promise<void> | null = null;
export function sendOverlay(overlay: NativeOverlay | null): Promise<void> {
  pending = overlay;
  if (!sending) {
    sending = (async () => {
      while (pending !== undefined) {
        const next = pending;
        pending = undefined;
        await invokeNative("octavius_preview_surface_set_overlay", { overlay: next });
      }
    })().finally(() => { sending = null; });
  }
  return sending;
}

export function useNativePassiveOverlays(canvas: CompositionSpace, grid: MonitorGridMode,
  guides: PreviewGuideState | null, enabled: boolean, playing: boolean, zoom: number, maskOverlay: NativeOverlay | null = null) {
  const geometry = useGuideGeometry(canvas, guides);
  const overlay = useMemo(() => {
    const passive = buildNativeOverlay({ width: canvas.width, height: canvas.height }, grid, guides, geometry, zoom);
    if (!maskOverlay) return passive;
    return { canvas: maskOverlay.canvas, shapes: [...(passive?.shapes ?? []), ...maskOverlay.shapes].slice(0, 2048) };
  }, [canvas.width, canvas.height, grid, guides, geometry, zoom, maskOverlay]);
  const playingRef = useRef(playing);
  playingRef.current = playing;
  useEffect(() => {
    if (!enabled) return;
    let cancelled = false;
    void sendOverlay(overlay).then(() => {
      if (!cancelled && !playingRef.current) refreshNativePreviewNow({ hardCancel: false, reason: "manual" });
    }).catch((error) => console.warn("Native preview overlay update failed", error));
    return () => { cancelled = true; };
  }, [enabled, overlay]);
  useEffect(() => () => { void sendOverlay(null).catch(() => {}); }, []);
}
