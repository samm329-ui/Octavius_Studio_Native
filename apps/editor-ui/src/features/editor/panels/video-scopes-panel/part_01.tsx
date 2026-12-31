"use client";
// Part 1 of the split module (mechanical; logic unchanged).
import React, { useState, useRef, useEffect, useCallback, useMemo } from "react";
import { X, Settings, Move } from "@/components/shared/premium-lucide";
import { cn } from "@/lib/utils";
import { useEngineSelector } from "../../engine/engine-provider";
import { setShowVideoScopes } from "../../engine/commands";
import { usePanelSelection } from "../../editor";
import { usePanelVisibility } from "../../panel-visibility-context";
import {
  captureFrameForScopes,
  computeScopes,
  fetchNativeScopes,
  getScopeData,
} from "../video-scopes/compute-scopes";
import { isNativeShell } from "../../bridge/native-event-bridge";
import {
  drawWaveform,
  drawRGBParade,
  drawVectorscope,
  drawHistogram,
} from "../video-scopes/render-scopes";
import { dispatchEditorCommand } from "../../bridge/dispatch-facade";
import { subscribeNativePreviewChange } from "../../player/native-preview";
export type LayoutMode = "2x2" | "horizontal" | "vertical" | "single";

export interface ScopeConfig {
  id: string;
  label: string;
  enabled: boolean;
}

// Presentational-only header mapping (title + quiet secondary tag).
// Falls back to scope.label for any unknown id; does not affect state.
export const SCOPE_HEADERS: Record<string, { title: string; tag?: string }> = {
  waveform: { title: "Waveform", tag: "Luma" },
  rgbParade: { title: "RGB Parade" },
  vectorscope: { title: "Vectorscope", tag: "YUV" },
  histogram: { title: "Histogram" },
};

function useVideoScopesState() {
  const [pos, setPos] = useState({ x: 80, y: 80 });
  const [size, setSize] = useState({ width: 600, height: 500 });
  const [layout, setLayout] = useState<LayoutMode>("2x2");
  const [showSettings, setShowSettings] = useState(false);
  const [scopes, setScopes] = useState<ScopeConfig[]>([
    { id: "waveform", label: "Waveform (Luma)", enabled: true },
    { id: "rgbParade", label: "RGB Parade", enabled: true },
    { id: "vectorscope", label: "Vectorscope YUV", enabled: true },
    { id: "histogram", label: "Histogram", enabled: false },
  ]);
  return { pos, setPos, size, setSize, layout, setLayout, showSettings, setShowSettings, scopes, setScopes };
}

export default function VideoScopesPanel() {
  const showVideoScopes = useEngineSelector((s) => s.ui?.showVideoScopes ?? false);
  const { panelVisibility } = usePanelVisibility();
  // Keep layout and scope choices when hidden, while releasing the panel's
  // frame capture, playback subscription and window listeners.
  const state = useVideoScopesState();
  return showVideoScopes || panelVisibility.videoScopes ? <VisibleVideoScopesPanel state={state} /> : null;
}

function VisibleVideoScopesPanel({ state }: { state: ReturnType<typeof useVideoScopesState> }) {
  const { pos, setPos, size, setSize, layout, setLayout, showSettings, setShowSettings, scopes, setScopes } = state;
  const showVideoScopes = useEngineSelector((s) => s.ui?.showVideoScopes ?? false);
  const isPlaying = useEngineSelector((s) => s.ui?.isPlaying ?? false);
  const { panelVisibility, setPanelVisible, togglePanelAnimated } = usePanelVisibility();
  const shouldShow = showVideoScopes || panelVisibility.videoScopes;
  const { selectedPanel, setSelectedPanel } = usePanelSelection();
  const isSelected = selectedPanel === "videoScopes";

  const handlePanelClick = useCallback((e: React.MouseEvent) => {
    e.stopPropagation();
    setSelectedPanel("videoScopes");
  }, [setSelectedPanel]);

  // Canvas refs
  const canvasRefs = useRef<Map<string, HTMLCanvasElement>>(new Map());
  const rafRef = useRef<number>(0);
  const dragging = useRef(false);
  const dragStart = useRef({ x: 0, y: 0, px: 0, py: 0 });
  const resizing = useRef(false);
  const resizeStart = useRef({ x: 0, y: 0, w: 0, h: 0 });
  const panelRef = useRef<HTMLDivElement>(null);

  const enabledScopes = useMemo(() => scopes.filter((s) => s.enabled), [scopes]);

  const close = useCallback(() => {
    try {
      togglePanelAnimated("videoScopes");
    } catch {
      void dispatchEditorCommand(setShowVideoScopes(false));
      setPanelVisible("videoScopes", false);
    }
  }, [togglePanelAnimated, setPanelVisible]);

  const toggleScope = useCallback((id: string) => {
    setScopes((prev) =>
      prev.map((s) => (s.id === id ? { ...s, enabled: !s.enabled } : s))
    );
  }, []);

  // ─── Drag handling ─────────────────────────────────────────────────────────

  const onDragStart = useCallback(
    (e: React.MouseEvent) => {
      e.preventDefault();
      dragging.current = true;
      dragStart.current = { x: e.clientX, y: e.clientY, px: pos.x, py: pos.y };
    },
    [pos]
  );

  useEffect(() => {
    // RAF-throttle drag/resize to avoid re-rendering on every mousemove.
    let rafId: number | null = null;
    let pendingPos: { x: number; y: number } | null = null;
    let pendingSize: { width: number; height: number } | null = null;

    const flush = () => {
      rafId = null;
      if (pendingPos) { setPos(pendingPos); pendingPos = null; }
      if (pendingSize) { setSize(pendingSize); pendingSize = null; }
    };

    const onMove = (e: MouseEvent) => {
      if (dragging.current) {
        const dx = e.clientX - dragStart.current.x;
        const dy = e.clientY - dragStart.current.y;
        pendingPos = { x: dragStart.current.px + dx, y: dragStart.current.py + dy };
      }
      if (resizing.current) {
        const dx = e.clientX - resizeStart.current.x;
        const dy = e.clientY - resizeStart.current.y;
        pendingSize = {
          width: Math.max(300, resizeStart.current.w + dx),
          height: Math.max(250, resizeStart.current.h + dy),
        };
      }
      if (rafId === null && (pendingPos || pendingSize)) {
        rafId = requestAnimationFrame(flush);
      }
    };
    const onUp = () => {
      dragging.current = false;
      resizing.current = false;
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    return () => {
      if (rafId !== null) cancelAnimationFrame(rafId);
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
  }, []);

  const onResizeStart = useCallback(
    (e: React.MouseEvent) => {
      e.preventDefault();
      e.stopPropagation();
      resizing.current = true;
      resizeStart.current = { x: e.clientX, y: e.clientY, w: size.width, h: size.height };
    },
    [size]
  );

  // ─── Scope rendering loop ─────────────────────────────────────────────────

  useEffect(() => {
    if (!shouldShow) return;

    let running = true;
    let inflight = false;
    let pendingCapture = false;
    let playbackTimer: ReturnType<typeof setTimeout> | null = null;
    // Skip the recompute when the delivered frame has not advanced, so a
    // panel-resize drag does not recompute all four scopes on every frame.
    let lastSequence: number | null = null;
    // Until a frame exists the panel must still look like a scope (surface,
    // IRE grid, vectorscope rings) instead of an empty dark rectangle.
    let paintedEmpty = false;

    const paint = (scopeData: ReturnType<typeof computeScopes>) => {
      for (const scope of enabledScopes) {
        const canvas = canvasRefs.current.get(scope.id);
        if (!canvas) continue;
        const ctx = canvas.getContext("2d");
        if (!ctx) continue;

        const w = canvas.width;
        const h = canvas.height;

        if (scope.id === "vectorscope") {
          drawVectorscope(ctx, scopeData, w);
        } else if (scope.id === "waveform") {
          drawWaveform(ctx, scopeData.waveform, w, h);
        } else if (scope.id === "rgbParade") {
          drawRGBParade(ctx, scopeData.rgbParade, w, h);
        } else if (scope.id === "histogram") {
          drawHistogram(ctx, scopeData.histogram, w, h);
        }
      }
    };

    const runCapture = () => {
      if (!running) return;
      if (inflight) {
        pendingCapture = true;
        return;
      }
      inflight = true;
      const done = () => {
        inflight = false;
        if (pendingCapture && running) {
          pendingCapture = false;
          runCapture();
        }
      };

      if (isNativeShell()) {
        void fetchNativeScopes()
          .then((native) => {
            if (!running) return;
            if (!native) {
              if (!paintedEmpty) {
                paintedEmpty = true;
                paint(getScopeData());
              }
            } else {
              paintedEmpty = false;
              if (native.sequence !== lastSequence) {
                lastSequence = native.sequence;
                paint(native.data);
              }
            }
          })
          .catch(() => {
            // Busy/stale/no-frame errors keep the last painted scope frame.
            if (!paintedEmpty && lastSequence === null && running) {
              paintedEmpty = true;
              paint(getScopeData());
            }
          })
          .finally(done);
        return;
      }

      void captureFrameForScopes().then(({ image, sequence }) => {
        if (!running) return;
        if (!image) {
          if (!paintedEmpty) {
            paintedEmpty = true;
            paint(getScopeData());
          }
        } else {
          paintedEmpty = false;
          if (sequence === null || sequence !== lastSequence) {
            lastSequence = sequence;
            paint(computeScopes(image));
          }
        }
      }).catch(() => {
        // A failed capture must not permanently suppress later frame updates.
      }).finally(done);
    };

    // Initial paint / capture on mount or toggle.
    runCapture();

    // When paused/idle, update ONLY when a new native frame is presented
    // instead of spinning a continuous 60-144 Hz requestAnimationFrame loop.
    const unsubFrame = subscribeNativePreviewChange(() => {
      if (!isPlaying && running) {
        runCapture();
      }
    });

    if (isPlaying) {
      const renderLoop = () => {
        if (!running) return;
        runCapture();
        playbackTimer = setTimeout(() => {
          if (running) {
            rafRef.current = requestAnimationFrame(renderLoop);
          }
        }, 66);
      };
      rafRef.current = requestAnimationFrame(renderLoop);
    }

    return () => {
      running = false;
      unsubFrame();
      if (playbackTimer !== null) clearTimeout(playbackTimer);
      cancelAnimationFrame(rafRef.current);
    };
  }, [shouldShow, enabledScopes, isPlaying]);

  // ─── Canvas sizing ────────────────────────────────────────────────────────

  const getScopeCanvasSize = useCallback(
    (idx: number, total: number, scopeId: string): { w: number; h: number } => {
      const padding = 6;
      const innerW = size.width - padding * 2 - 8; // account for scrollbar

      // Vectorscope is always square (circular plot)
      if (scopeId === "vectorscope") {
        if (layout === "2x2" || total <= 1) {
          const cols = total <= 1 ? 1 : 2;
          const cellW = Math.floor((innerW - padding * (cols - 1)) / cols);
          return { w: cellW, h: cellW };
        }
        if (layout === "horizontal") {
          const cellW = Math.floor((innerW - padding * (total - 1)) / total);
          return { w: cellW, h: cellW };
        }
        if (layout === "vertical") {
          return { w: innerW, h: innerW };
        }
        return { w: innerW, h: innerW };
      }

      // Non-vectorscope scopes adopt their row partner's height so every
      // card within a row shares identical geometry (no dead space).
      let rowH: number | null = null;
      if (layout === "2x2" && total > 1) {
        const partner = enabledScopes[idx % 2 === 0 ? idx + 1 : idx - 1];
        if (partner?.id === "vectorscope") {
          rowH = Math.floor((innerW - padding) / 2);
        }
      } else if (layout === "horizontal" && total > 1) {
        if (enabledScopes.some((s) => s.id === "vectorscope")) {
          rowH = Math.floor((innerW - padding * (total - 1)) / total);
        }
      }

      if (layout === "2x2" || total <= 1) {
        const cols = total <= 1 ? 1 : 2;
        const cellW = Math.floor((innerW - padding * (cols - 1)) / cols);
        const cellH = rowH ?? Math.floor(cellW * 0.75); // 4:3 aspect
        return { w: cellW, h: cellH };
      }

      if (layout === "horizontal") {
        const cellW = Math.floor((innerW - padding * (total - 1)) / total);
        const cellH = rowH ?? Math.floor(cellW * 0.75);
        return { w: cellW, h: cellH };
      }

      if (layout === "vertical") {
        const cellW = innerW;
        const cellH = Math.floor(cellW * 0.6);
        return { w: cellW, h: cellH };
      }

      // Single
      return { w: innerW, h: Math.floor(innerW * 0.7) };
    },
    [layout, size.width, enabledScopes]
  );

  // ─── Grid layout CSS ─────────────────────────────────────────────────────

  const getGridStyle = useCallback((): React.CSSProperties => {
    const padding = 6;

    if (layout === "2x2") {
      return {
        display: "grid",
        gridTemplateColumns: "1fr 1fr",
        gap: padding,
        padding,
      };
    }

    if (layout === "horizontal") {
      return {
        display: "grid",
        gridTemplateColumns: `repeat(${Math.max(enabledScopes.length, 1)}, 1fr)`,
        gap: padding,
        padding,
      };
    }

    if (layout === "vertical") {
      return {
        display: "flex",
        flexDirection: "column",
        gap: padding,
        padding,
      };
    }

    // Single
    return {
      display: "flex",
      flexDirection: "column",
      padding,
    };
  }, [layout, enabledScopes.length]);

  // ─── Visibility ───────────────────────────────────────────────────────────

  if (!shouldShow) return null;

  return (
    <div
      ref={panelRef}
      className={cn(
        "fixed z-[100] flex flex-col rounded-lg border border-border shadow-2xl overflow-hidden",
        "bg-[#111214]"
      )}
      style={{
        left: pos.x,
        top: pos.y,
        width: size.width,
        height: size.height,
        minWidth: 300,
        minHeight: 250,
      }}
      onClick={handlePanelClick}
    >
      {/* Selection highlight ring */}
      {isSelected && (
        <div className="absolute inset-0 pointer-events-none ring-1 ring-[rgba(139,120,214,0.45)] ring-inset z-50 rounded-lg" />
      )}
      {/* Header — draggable */}
      <div
        className="flex items-center justify-between px-3 py-1.5 bg-background border-b border-border cursor-move select-none shrink-0"
        onMouseDown={onDragStart}
      >
        <div className="flex items-center gap-2">
          <Move className="w-3 h-3 text-muted-foreground" />
          <span className="text-xs font-medium text-foreground">Video Scopes</span>
        </div>
        <div className="flex items-center gap-1">
          <button
            onClick={(e) => {
              e.stopPropagation();
              setShowSettings((v) => !v);
            }}
            className="p-1 rounded hover:bg-muted transition-colors"
          >
            <Settings className="w-3.5 h-3.5 text-muted-foreground" />
          </button>
          <button
            onClick={(e) => {
              e.stopPropagation();
              close();
            }}
            className="p-1 rounded hover:bg-destructive/20 transition-colors"
          >
            <X className="w-3.5 h-3.5 text-muted-foreground" />
          </button>
        </div>
      </div>

      {/* Settings bar */}
      {showSettings && (
        <div className="flex flex-wrap items-center gap-3 px-3 py-2 bg-background/80 border-b border-border shrink-0">
          {/* Layout selector */}
          <div className="flex items-center gap-1.5">
            <span className="text-[11px] text-muted-foreground">Layout</span>
            <select
              value={layout}
              onChange={(e) => setLayout(e.target.value as LayoutMode)}
              className="bg-card text-foreground text-[11px] rounded-md px-2 py-1 border border-border outline-none"
            >
              <option value="2x2">2×2 Grid</option>
              <option value="horizontal">Horizontal</option>
              <option value="vertical">Vertical</option>
              <option value="single">Single</option>
            </select>
          </div>

          {/* Scope toggles */}
          <div className="flex items-center gap-3">
            {scopes.map((s) => (
              <label key={s.id} className="flex items-center gap-1 cursor-pointer">
                <input
                  type="checkbox"
                  checked={s.enabled}
                  onChange={() => toggleScope(s.id)}
                  className="w-3 h-3 accent-primary"
                />
                <span className="text-[11px] text-muted-foreground">{s.label}</span>
              </label>
            ))}
          </div>
        </div>
      )}

      {/* Scope render area — scrollable */}
      <div
        className="flex-1 overflow-y-auto overflow-x-hidden no-scrollbar"
        style={{ minHeight: 0 }}
      >
        {enabledScopes.length === 0 && (
          <div className="flex items-center justify-center h-full text-[11px] text-muted-foreground">
            Enable a scope from settings
          </div>
        )}

        <div style={getGridStyle()}>
          {enabledScopes.map((scope, idx) => {
            const canvasSize = getScopeCanvasSize(idx, enabledScopes.length, scope.id);

            return (
              <div
                key={scope.id}
                className="flex flex-col rounded-md border border-border/40 bg-[#0D0E10] overflow-hidden"
              >
                <div className="flex items-center justify-between px-2 py-1 border-b border-border/40">
                  <span className="text-[10px] font-medium text-foreground/70 uppercase tracking-[0.1em]">
                    {SCOPE_HEADERS[scope.id]?.title ?? scope.label}
                  </span>
                  {SCOPE_HEADERS[scope.id]?.tag && (
                    <span className="text-[9px] uppercase tracking-[0.1em] text-muted-foreground/50">
                      {SCOPE_HEADERS[scope.id].tag}
                    </span>
                  )}
                </div>
                <canvas
                  ref={(el) => {
                    if (el) canvasRefs.current.set(scope.id, el);
                    else canvasRefs.current.delete(scope.id);
                  }}
                  width={canvasSize.w}
                  height={canvasSize.h}
                  className="w-full"
                  style={{ display: "block" }}
                />
              </div>
            );
          })}
        </div>
      </div>

      {/* Resize handle */}
      <div
        className="absolute bottom-0 right-0 w-4 h-4 cursor-nwse-resize shrink-0"
        onMouseDown={onResizeStart}
      >
        <svg className="w-4 h-4 text-muted-foreground/50" viewBox="0 0 16 16">
          <path
            d="M14 16L16 14M10 16L16 10M6 16L16 6"
            stroke="currentColor"
            strokeWidth="1"
            fill="none"
          />
        </svg>
      </div>
    </div>
  );
}
