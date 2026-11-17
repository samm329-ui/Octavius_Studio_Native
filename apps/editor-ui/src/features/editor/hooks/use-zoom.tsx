import { useCallback, useEffect, useRef, useState } from "react";

import { previewDiagEnabled } from "../bridge/preview-diag";
import { displayModeZoom, type DisplayMode } from "../player/preview-geometry";

interface ISize {
  width: number;
  height: number;
}

export interface UseZoomResult {
  /** CSS-px zoom the monitor paints at (DOM + native fit twin). */
  zoom: number;
  /** Pinch/wheel zoom — switches the monitor into `custom` mode. */
  handlePinch: (e: unknown) => void;
  /** Recompute the zoom for the current container size + mode. */
  recalculateZoom: () => void;
}

/**
 * Monitor zoom model — driven by the ACTIVE DISPLAY MODE.
 *
 * `fit`     — contain-fit, no 1x cap (the fit fills the bound axis; that is
 *             what the Rust destination rect computes too — the two sides
 *             must agree to the pixel).
 * `fill`    — cover-fit (max ratio), overflow centered.
 * `actual`  — 1 sequence pixel == 1 physical pixel → `dpr` in CSS px.
 * `custom`  — user zoom (pinch), initialized from the previous value.
 *
 * The fit formula is shared via `preview-geometry.ts` with the Rust
 * presenter, so the DOM canvas and the native swapchain land on the same
 * rectangle. Measurement here is CSS px; the Rust side measures physical
 * px; the ratio is dpr-invariant.
 *
 * `onModeSwitch` is invoked with `custom` when the user pinches, so the
 * owning component can sync its mode state (and the Custom chip lights up).
 */
function useZoom(
  containerRef: React.RefObject<HTMLDivElement>,
  size: ISize,
  mode: DisplayMode = "fit",
  onModeSwitch?: (next: DisplayMode) => void,
): UseZoomResult {
  const [zoom, setZoomState] = useState(0.5);
  const currentZoomRef = useRef(0.5);
  const modeRef = useRef(mode);
  const onModeSwitchRef = useRef(onModeSwitch);
  onModeSwitchRef.current = onModeSwitch;

  const setZoom = useCallback((next: number) => {
    currentZoomRef.current = next;
    setZoomState(next);
  }, []);

  const calculateZoom = useCallback(() => {
    const container = containerRef.current;
    if (!container) return;

    const containerHeight = container.clientHeight;
    const containerWidth = container.clientWidth;
    const { width, height } = size;

    if (width <= 0 || height <= 0) {
      if (previewDiagEnabled()) {
        console.log("Zoom: invalid size", width, height);
      }
      return;
    }

    if (modeRef.current === "custom") {
      // Custom zoom is user-owned; the auto fit never overrides it.
      if (previewDiagEnabled()) {
        console.log("Zoom kept (custom):", currentZoomRef.current);
      }
      return;
    }

    const dpr =
      typeof window !== "undefined" && window.devicePixelRatio
        ? window.devicePixelRatio
        : 1;
    const desiredZoom = displayModeZoom(
      modeRef.current,
      containerWidth,
      containerHeight,
      width,
      height,
      dpr,
    );
    const finalZoom = Math.max(0.1, Math.min(desiredZoom, 8));
    if (previewDiagEnabled()) {
      console.log(
        "Zoom calculated:",
        finalZoom,
        "for canvas:",
        width,
        "x",
        height,
        "container:",
        containerWidth,
        "x",
        containerHeight,
        "mode:",
        modeRef.current,
      );
    }
    setZoom(finalZoom);
  }, [containerRef, size, setZoom]);

  // Sync the mode ref and recompute when the mode changes.
  useEffect(() => {
    modeRef.current = mode;
    const t = setTimeout(calculateZoom, 0);
    return () => clearTimeout(t);
  }, [mode, calculateZoom]);

  // Calculate zoom when size changes
  useEffect(() => {
    if (size?.width > 0 && size?.height > 0) {
      // Small delay to ensure container is rendered
      const timer = setTimeout(calculateZoom, 50);
      return () => clearTimeout(timer);
    }
  }, [size, calculateZoom]);

  // Listen for resize
  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    const resizeObserver = new ResizeObserver(() => {
      requestAnimationFrame(calculateZoom);
    });

    resizeObserver.observe(container);

    const handleWindowResize = () => {
      requestAnimationFrame(calculateZoom);
    };

    window.addEventListener("resize", handleWindowResize);

    // Calculate initial zoom with delay
    const initialTimer = setTimeout(calculateZoom, 100);

    return () => {
      resizeObserver.disconnect();
      window.removeEventListener("resize", handleWindowResize);
      clearTimeout(initialTimer);
    };
  }, [containerRef, calculateZoom]);

  const handlePinch = useCallback(
    (e: unknown) => {
      const deltaY = (e as { inputEvent?: { deltaY?: number } }).inputEvent
        ?.deltaY;
      if (deltaY === undefined) return;
      // A pinch gesture IS custom zoom — the monitor leaves fit for it.
      if (modeRef.current !== "custom") {
        modeRef.current = "custom";
        onModeSwitchRef.current?.("custom");
      }
      const delta = deltaY > 0 ? 0.0085 : -0.0085;
      const currentZoom = currentZoomRef.current;
      const newZoom = currentZoom + delta;
      if (newZoom >= 0.1 && newZoom <= 8) {
        setZoom(newZoom);
      }
    },
    [setZoom],
  );

  return { zoom, handlePinch, recalculateZoom: calculateZoom };
}

export default useZoom;
