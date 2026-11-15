"use client";

/**
 * curve-graph — SVG graph for one keyframe pair (§1.13) — PIXEL-PRECISION SPEC
 *
 * Rendered in PIXEL SPACE (no viewBox scaling): the SVG fills its measured
 * container and every coordinate is computed in px. This keeps node/handle
 * geometry exactly at spec sizes regardless of panel dimensions (§14/§15/§60)
 * while the curve's logical (u, progress) mapping stays resize-invariant (§53).
 *
 * Spec contract:
 * - Canvas #09090C, border rgba(255,255,255,.06), radius 8, no shadow (§10)
 * - Plot region inset by padding — curve never touches SVG boundary (§21)
 * - Grid 8×8 rgba(255,255,255,.035), major .055 (§11)
 * - Diagonal 0,0→1,1 opacity 0.10 dashed (§12)
 * - Curve #A78BFA 1.5px compact / 2px expanded (§13)
 * - Endpoint diamonds 7-9px, interior hollow diamonds, handle circles (§14)
 * - Handles: visible ~6px, hit zone 16-20px, 1px handle lines (§14/§15)
 * - Playhead 1px rgba(239,68,68,.85) + top indicator (§16)
 * - Axis labels 10-11px: bottom 0-100%, left 1.0/0.5/0.0 (§17/§43)
 * - Overshoot auto-extends Y domain, never clips (§17/§22/§54)
 * - Velocity #54B989 / Acceleration #EFB44A derived — no handles (§18)
 * - Multi-point: stitched context + brighter active segment (§51)
 */

import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Keyframe, KeyframeTrack } from "../../engine/keyframe-engine";
import { segmentProgress, resolveOutgoingHandle, resolveIncomingHandle } from "../../engine/keyframe-engine";
import { sampleStitchedTrack, nodePositions } from "./track-view";
import { velocityAt, accelerationAt } from "../curve-math";

export interface CurveGraphProps {
  track?: KeyframeTrack;
  activePairIndex: number;
  onHandleDrag: (keyframeId: string, side: "in" | "out", dx: number, dy: number) => void;
  playheadRatio: number | null;
  playheadRatioTrack?: number | null;
  onAddNode?: (timeMs: number, value: number) => void;
  onDeleteNode?: (keyframeId: string) => void;
  onNodeClick?: (keyframeId: string, timeMs: number) => void;
  yDomain?: { min: number; max: number };
  /** Fallback height before measurement (px). */
  height?: number;
  viewMode?: "value" | "velocity" | "acceleration" | "track";
  multiPoint?: boolean;
}

const SAMPLES = 96;

// Per-track segment sample caches, keyed on track object identity (tracks are
// immutable value objects — any edit yields a new object, so entries go stale
// and are collected by the WeakMap).
const segmentSampleCache = new WeakMap<KeyframeTrack, Map<string, { u: number; y: number }[]>>();

function cachedSegmentSamples(
  track: KeyframeTrack,
  pairIndex: number,
  k0: Keyframe,
  k1: Keyframe,
  n: number,
): { u: number; y: number }[] {
  const key = `${pairIndex}|${n}|${k0.interpolation}|${k1.interpolation}`;
  let byPair = segmentSampleCache.get(track);
  const hit = byPair?.get(key);
  if (hit) return hit;
  const out: { u: number; y: number }[] = [];
  for (let i = 0; i <= n; i++) {
    const u = i / n;
    let y = segmentProgress(k0, k1, u);
    if (!Number.isFinite(y)) y = u;
    out.push({ u, y });
  }
  if (!byPair) {
    byPair = new Map();
    segmentSampleCache.set(track, byPair);
  }
  byPair.set(key, out);
  return out;
}

// Plot padding (px) — §21: nodes/handles/labels never touch the boundary
const PAD_L = 30;
const PAD_R = 12;
const PAD_T = 12;
const PAD_B = 20;



export const CurveGraph: React.FC<CurveGraphProps> = ({
  track,
  activePairIndex,
  onHandleDrag,
  playheadRatio,
  playheadRatioTrack,
  onAddNode,
  onDeleteNode,
  onNodeClick,
  yDomain,
  height = 260,
  viewMode = "value",
  multiPoint = false,
}) => {
  const rootRef = useRef<HTMLDivElement>(null);
  const svgRef = useRef<SVGSVGElement>(null);
  const [hoverHandle, setHoverHandle] = useState<{ kfId: string; side: "in" | "out" } | null>(null);
  const [dims, setDims] = useState({ w: 0, h: height });

  // §52: ResizeObserver-driven measurement — CSS size follows container,
  // logical curve coordinates never change with resize (§53)
  useEffect(() => {
    const el = rootRef.current;
    if (!el) return;
    const ro = new ResizeObserver((entries) => {
      for (const e of entries) {
        setDims({ w: Math.round(e.contentRect.width), h: Math.round(e.contentRect.height) });
      }
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const sorted = useMemo(() => {
    if (!track) return [];
    return [...track.keyframes].sort((a, b) => a.time - b.time);
  }, [track]);

  const pair = useMemo(() => {
    if (sorted.length < 2) return null;
    const i = Math.max(0, Math.min(activePairIndex, sorted.length - 2));
    const k0 = sorted[i];
    const k1 = sorted[i + 1];
    if (!k0 || !k1 || (k1.time - k0.time) <= 0) return null;
    return { k0, k1, index: i };
  }, [sorted, activePairIndex]);

  const samples = useMemo(() => {
    if (!pair || !track) return [];
    return cachedSegmentSamples(track, pair.index, pair.k0, pair.k1, SAMPLES);
  }, [pair, track]);

  const viewSamples = useMemo(() => {
    if (!pair) return samples;
    if (viewMode === "value" || !viewMode) return samples;
    const { k0, k1 } = pair;
    const segDuration = Math.max(1e-6, k1.time - k0.time);
    const sampler = (u: number) => segmentProgress(k0, k1, u);
    // Per-millisecond scaling: Velocity = d(progress)/dt [progress/ms],
    // Acceleration = d²(progress)/dt² [progress/ms²].
    const scale = viewMode === "velocity" ? segDuration : segDuration * segDuration;
    const fn = viewMode === "velocity" ? (u: number) => velocityAt(sampler, u) : (u: number) => accelerationAt(sampler, u);
    return samples.map(({ u }) => ({ u, y: fn(u) / scale }));
  }, [samples, pair, viewMode]);

  const effectiveSamples = viewMode === "value" || !viewMode ? samples : viewSamples;

  const derivedDomain = useMemo(() => {
    if (yDomain) return yDomain;
    // All/overview mode: normalized value domain 0..1 across the whole track
    if (viewMode === "track") return { min: 0, max: 1 };
    if (viewMode === "value" || !viewMode) {
      // Extend domain to include handle Y positions — dragged overshoot handles
      // must never clip at the top/bottom of the plot (§22/§54)
      let min = -0.15;
      let max = 1.15;
      if (pair) {
        const candidates = [pair.k0.outHandle?.[1], pair.k1.inHandle?.[1]];
        for (const y of candidates) {
          if (typeof y === "number" && Number.isFinite(y)) {
            if (y < min) min = y;
            if (y > max) max = y;
          }
        }
      }
      // Pad so the handle circle + stroke never touch the boundary
      return { min: min - 0.06, max: max + 0.06 };
    }
    if (effectiveSamples.length === 0) return { min: -1, max: 2 };
    // Derived modes can contain one wild sample (vertical tangents on circ-
    // family curves). A min/max domain would flatten the whole curve into
    // noise. Use a 2nd–98th percentile domain; the extreme points clip at
    // the plot boundary instead of dominating it.
    const ys = effectiveSamples
      .map((s) => s.y)
      .filter((v) => Number.isFinite(v))
      .sort((a, b) => a - b);
    if (ys.length === 0) return { min: -1, max: 2 };
    const lo = ys[Math.max(0, Math.floor(ys.length * 0.02) - 1)] ?? ys[0];
    const hi = ys[Math.min(ys.length - 1, Math.ceil(ys.length * 0.98) - 1)] ?? ys[ys.length - 1];
    const span = hi - lo || Math.abs(hi) || 1;
    const pad = span * 0.18 || 0.5;
    return { min: lo - pad, max: hi + pad };
  }, [yDomain, viewMode, pair, effectiveSamples]);

  const domain = derivedDomain;
  const yRange = domain.max - domain.min;

  const plotW = Math.max(10, dims.w - PAD_L - PAD_R);
  const plotH = Math.max(10, dims.h - PAD_T - PAD_B);

  const toPx = useCallback(
    (u: number, y: number): [number, number] => {
      const normY = (y - domain.min) / yRange;
      return [PAD_L + u * plotW, PAD_T + (1 - normY) * plotH];
    },
    [domain, yRange, plotW, plotH],
  );

  // Inverse mapping for pointer input (px → curve space)
  const fromClient = useCallback(
    (clientX: number, clientY: number) => {
      const rect = svgRef.current?.getBoundingClientRect();
      if (!rect) return null;
      const px = clientX - rect.left - PAD_L;
      const py = clientY - rect.top - PAD_T;
      const u = Math.max(0, Math.min(1, px / plotW));
      const normY = 1 - py / plotH;
      const y = domain.min + normY * yRange;
      return { u, y };
    },
    [domain, yRange, plotW, plotH],
  );

  const dragRef = useRef<{ kfId: string; side: "in" | "out" } | null>(null);

  const handlePointerDown = useCallback(
    (e: React.PointerEvent, kfId: string, side: "in" | "out") => {
      if (viewMode !== "value" && viewMode) return;
      e.preventDefault();
      dragRef.current = { kfId, side };
      (e.currentTarget as Element).setPointerCapture(e.pointerId);
    },
    [viewMode],
  );

  const handlePointerMove = useCallback(
    (e: React.PointerEvent) => {
      const drag = dragRef.current;
      if (!drag) return;
      const m = fromClient(e.clientX, e.clientY);
      if (!m) return;
      onHandleDrag(drag.kfId, drag.side, Math.max(0, Math.min(1, m.u)), m.y);
    },
    [onHandleDrag, fromClient],
  );

  const handlePointerUp = useCallback((e: React.PointerEvent) => {
    dragRef.current = null;
    try {
      (e.currentTarget as Element).releasePointerCapture(e.pointerId);
    } catch {}
  }, []);

  const handleGraphDoubleClick = useCallback(
    (e: React.MouseEvent) => {
      if (viewMode !== "value" && viewMode) return;
      if (!track || !onAddNode || !pair) return;
      if ((e.target as Element).closest("[data-handle]")) return;
      const m = fromClient(e.clientX, e.clientY);
      if (!m) return;
      const k0Val = typeof pair.k0.value === "number" ? pair.k0.value : Number(pair.k0.value) || 0;
      const k1Val = typeof pair.k1.value === "number" ? pair.k1.value : Number(pair.k1.value) || 0;
      const p = segmentProgress(pair.k0, pair.k1, m.u);
      const y = Number.isFinite(p) ? p : m.u;
      const value = k0Val + (k1Val - k0Val) * y;
      const timeMs = pair.k0.time + m.u * (pair.k1.time - pair.k0.time);
      onAddNode(Math.max(0, Math.round(timeMs)), value);
    },
    [track, pair, onAddNode, viewMode, fromClient],
  );

  const isMultiPoint = multiPoint && sorted.length > 2;
  const stitchedSamples = useMemo(() => {
    if (!isMultiPoint || !track) return [];
    return sampleStitchedTrack(track, sorted, 24);
  }, [isMultiPoint, track, sorted]);

  // All/overview mode (§ user request): stitched whole-track curve, one path per
  // segment — active segment bright purple, others dimmed; x = full track span
  const isTrack = viewMode === "track";
  const trackSegments = useMemo(() => {
    if (!isTrack || !track || sorted.length < 2) return [];
    const s = sampleStitchedTrack(track, sorted, 40);
    const groups: { idx: number; d: string }[] = [];
    let cur: { idx: number; d: string } | null = null;
    for (const p of s) {
      const x = PAD_L + p.u * plotW;
      const y = PAD_T + (1 - p.y) * plotH;
      if (!cur || cur.idx !== p.segmentIndex) {
        cur = { idx: p.segmentIndex, d: `M ${x.toFixed(2)},${y.toFixed(2)}` };
        groups.push(cur);
      } else {
        cur.d += ` L ${x.toFixed(2)},${y.toFixed(2)}`;
      }
    }
    return groups;
  }, [isTrack, track, sorted, plotW, plotH]);

  const showAllNodes = isMultiPoint || isTrack;
  const allNodes = useMemo(() => {
    if (!showAllNodes || !track) return [];
    return nodePositions(track, sorted);
  }, [showAllNodes, track, sorted]);

  // ── Empty placeholder (standalone use; CurveTab owns the full empty state) ──
  if (!track || sorted.length < 2 || !pair) {
    return (
      <div ref={rootRef} className="flex flex-col items-center justify-center rounded-[8px] border border-white/[0.06] bg-[#09090C] px-6 py-8 text-center" style={{ height, minHeight: 150 }}>
        <svg width={20} height={20} viewBox="0 0 20 20" fill="none" className="text-white/25">
          <path d="M3 16 L3 4 M3 16 L16 16" stroke="currentColor" strokeWidth={1.4} strokeLinecap="round" strokeLinejoin="round" />
          <circle cx={5.5} cy={12.5} r={1.3} fill="currentColor" opacity={0.9} />
          <circle cx={10} cy={8} r={1.3} fill="currentColor" opacity={0.9} />
          <circle cx={14.5} cy={11.5} r={1.3} fill="currentColor" opacity={0.9} />
          <path d="M5.5 12.5 C7.5 10.5 8.5 9 10 8 C11.8 6.9 13 10.7 14.5 11.5" stroke="#A78BFA" strokeWidth={1.2} fill="none" strokeLinecap="round" opacity={0.9} />
        </svg>
        <p className="text-[11px] leading-[17px] tracking-[-0.01em] text-white/35 max-w-[220px] mt-3">Select a clip and property with at least two keyframes to edit its curve.</p>
      </div>
    );
  }

  const { k0, k1 } = pair;
  const outH = resolveOutgoingHandle(k0);
  const inH = resolveIncomingHandle(k1);

  const outPos = toPx(outH[0], outH[1]);
  const inPos = toPx(inH[0], inH[1]);
  const startPos = toPx(0, 0);
  const endPos = toPx(1, 1);

  const curveColor = viewMode === "velocity" ? "#54B989" : viewMode === "acceleration" ? "#EFB44A" : "#A78BFA";
  const isExpanded = dims.h >= 300;
  const curveStrokeW = viewMode !== "value" && viewMode ? 1.3 : isExpanded ? 2 : 1.5;

  const pathD = useMemo(() => {
    if (effectiveSamples.length === 0) return "";
    const clip = (y: number) => Math.max(-10, Math.min(10, y));
    let d = `M ${toPx(effectiveSamples[0].u, effectiveSamples[0].y).map((v) => v.toFixed(2)).join(",")}`;
    for (let i = 1; i < effectiveSamples.length; i++) {
      d += ` L ${toPx(effectiveSamples[i].u, effectiveSamples[i].y).map((v) => v.toFixed(2)).join(",")}`;
    }
    return d;
  }, [effectiveSamples, toPx]);

  const diagD = `M ${startPos.map((v) => v.toFixed(2)).join(",")} L ${endPos.map((v) => v.toFixed(2)).join(",")}`;

  const outSelected = hoverHandle?.kfId === k0.id && hoverHandle?.side === "out";
  const inSelected = hoverHandle?.kfId === k1.id && hoverHandle?.side === "in";

  // Axis label positions (px)
  const yLabelFor = (val: number) => PAD_T + (1 - (val - domain.min) / yRange) * plotH;
  const xLabelFor = (u: number) => PAD_L + u * plotW;

  const isValueMode = viewMode === "value" || !viewMode;

  return (
    <div
      ref={rootRef}
      data-no-panel-toggle
      className="relative select-none w-full h-full min-w-0 min-h-0 rounded-[8px] border border-white/[0.06] bg-[#09090C] overflow-hidden"
      style={{ minHeight: 150 }}
      onDoubleClick={(e) => {
        e.preventDefault();
        e.stopPropagation();
      }}
    >
      {dims.w > 0 && (
        <svg
          ref={svgRef}
          width={dims.w}
          height={dims.h}
          className="absolute inset-0 touch-none"
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
          onDoubleClick={handleGraphDoubleClick}
          style={{ cursor: isValueMode ? undefined : "default" }}
        >
          {/* Grid 8×8 — §11, drawn within padded plot region */}
          {Array.from({ length: 9 }).map((_, i) => {
            const gx = PAD_L + (i / 8) * plotW;
            const gy = PAD_T + (i / 8) * plotH;
            const isMajor = i === 0 || i === 4 || i === 8;
            return (
              <g key={`grid-${i}`}>
                <line x1={gx} y1={PAD_T} x2={gx} y2={PAD_T + plotH} stroke={isMajor ? "rgba(255,255,255,0.055)" : "rgba(255,255,255,0.035)"} strokeWidth={1} />
                <line x1={PAD_L} y1={gy} x2={PAD_L + plotW} y2={gy} stroke={isMajor ? "rgba(255,255,255,0.055)" : "rgba(255,255,255,0.035)"} strokeWidth={1} />
              </g>
            );
          })}

          {/* Diagonal linear reference — §12 */}
          <path d={diagD} fill="none" stroke="rgba(255,255,255,0.10)" strokeWidth={1} strokeDasharray="3 3" />

          {/* y=0 / y=1 guides — faint purple */}
          <line x1={PAD_L} y1={toPx(0, 0)[1]} x2={PAD_L + plotW} y2={toPx(0, 0)[1]} stroke="rgba(167,139,250,0.14)" strokeWidth={1} strokeDasharray="4 4" />
          <line x1={PAD_L} y1={toPx(0, 1)[1]} x2={PAD_L + plotW} y2={toPx(0, 1)[1]} stroke="rgba(167,139,250,0.14)" strokeWidth={1} strokeDasharray="4 4" />

          {/* Multi-point stitched context — §51 (dimmer; active segment drawn brighter below) */}
          {isMultiPoint &&
            (() => {
              let d = "";
              for (let i = 0; i < stitchedSamples.length; i++) {
                const s = stitchedSamples[i];
                const x = PAD_L + s.u * plotW;
                const y = PAD_T + (1 - s.y) * plotH;
                d += i === 0 ? `M ${x.toFixed(2)},${y.toFixed(2)}` : ` L ${x.toFixed(2)},${y.toFixed(2)}`;
              }
              return <path d={d} fill="none" stroke="rgba(255,255,255,0.15)" strokeWidth={1} strokeLinejoin="round" />;
            })()}

          {/* Active curve — §13; All mode: one path per segment, active bright (§51) */}
          {isTrack ? (
            trackSegments.map(({ idx, d }) => (
              <path
                key={`seg-${idx}`}
                d={d}
                fill="none"
                stroke={idx === activePairIndex ? curveColor : "rgba(255,255,255,0.28)"}
                strokeWidth={idx === activePairIndex ? curveStrokeW : 1.2}
                strokeLinejoin="round"
                strokeLinecap="round"
                className="pointer-events-none"
              />
            ))
          ) : (
            <path d={pathD} fill="none" stroke={curveColor} strokeWidth={curveStrokeW} strokeLinejoin="round" strokeLinecap="round" className={isValueMode ? "" : "pointer-events-none"} />
          )}

          {/* Handle lines 1px — §14, Value mode only */}
          {isValueMode && (
            <>
              <line x1={startPos[0]} y1={startPos[1]} x2={outPos[0]} y2={outPos[1]} stroke="rgba(167,139,250,0.32)" strokeWidth={1} />
              <line x1={endPos[0]} y1={endPos[1]} x2={inPos[0]} y2={inPos[1]} stroke="rgba(167,139,250,0.32)" strokeWidth={1} />
            </>
          )}

          {/* Playhead — §16: 1px @0.85 + top dot; All mode uses whole-track ratio */}
          {(() => {
            const ratio = isTrack ? (playheadRatioTrack ?? null) : playheadRatio;
            if (ratio === null || ratio < 0 || ratio > 1) return null;
            return (
              <g className="pointer-events-none">
                <line x1={PAD_L + ratio * plotW} y1={PAD_T} x2={PAD_L + ratio * plotW} y2={PAD_T + plotH} stroke="rgba(239,68,68,0.85)" strokeWidth={1} />
                <circle cx={PAD_L + ratio * plotW} cy={PAD_T} r={2.5} fill="#EF4444" />
              </g>
            );
          })()}

          {/* Endpoint diamonds — §14: 7-9px (8px diagonal); All mode: from node range */}
          {(() => {
            const ep0 = isTrack && allNodes.length > 0
              ? [PAD_L + allNodes[0].u * plotW, PAD_T + (1 - allNodes[0].y) * plotH]
              : startPos;
            const ep1 = isTrack && allNodes.length > 0
              ? [PAD_L + allNodes[allNodes.length - 1].u * plotW, PAD_T + (1 - allNodes[allNodes.length - 1].y) * plotH]
              : endPos;
            return (
              <g className="pointer-events-none">
                <rect x={ep0[0] - 2.9} y={ep0[1] - 2.9} width={5.8} height={5.8} fill="#A78BFA" stroke="#C4B2FF" strokeWidth={1} transform={`rotate(45 ${ep0[0]} ${ep0[1]})`} />
                <rect x={ep1[0] - 2.9} y={ep1[1] - 2.9} width={5.8} height={5.8} fill="#A78BFA" stroke="#C4B2FF" strokeWidth={1} transform={`rotate(45 ${ep1[0]} ${ep1[1]})`} />
              </g>
            );
          })()}

          {/* Interior nodes — hollow diamonds + 16px hit area (§14, touch-target) */}
          {showAllNodes &&
            allNodes.map(({ kf, u, y }, idx) => {
              const isEndpoint = idx === 0 || idx === allNodes.length - 1;
              if (isEndpoint) return null;
              const x = PAD_L + u * plotW;
              const yy = PAD_T + (1 - y) * plotH;
              const isActiveInterior = activePairIndex === idx || activePairIndex === idx - 1;
              return (
                <g
                  key={kf.id}
                  onClick={(e) => {
                    e.stopPropagation();
                    onNodeClick?.(kf.id, kf.time);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Delete" || e.key === "Backspace") {
                      e.stopPropagation();
                      onDeleteNode?.(kf.id);
                    }
                  }}
                  tabIndex={0}
                  className="cursor-pointer focus:outline-none focus-visible:ring-1 focus-visible:ring-[#A78BFA]/60"
                  role="button"
                  aria-label={`Interior keyframe at ${kf.time}ms`}
                >
                  <circle cx={x} cy={yy} r={8} fill="transparent" />
                  <rect x={x - 2.2} y={yy - 2.2} width={4.4} height={4.4} fill={isActiveInterior ? "rgba(167,139,250,0.9)" : "rgba(255,255,255,0.14)"} stroke={isActiveInterior ? "#C4B2FF" : "rgba(255,255,255,0.28)"} strokeWidth={1} transform={`rotate(45 ${x} ${yy})`} className="pointer-events-none" />
                </g>
              );
            })}

          {/* Handles — visible ~6px circle, hit zone 18px (§15) */}
          {isValueMode && (
            <g
              data-handle
              tabIndex={0}
              role="slider"
              aria-valuemin={0}
              aria-valuemax={1}
              aria-valuenow={Number(outH[0].toFixed(2))}
              aria-label={`Out handle for ${track?.property ?? "curve"} at ${k0.time}ms`}
              onPointerDown={(e) => handlePointerDown(e, k0.id, "out")}
              onPointerEnter={() => setHoverHandle({ kfId: k0.id, side: "out" })}
              onPointerLeave={() => setHoverHandle((h) => (h?.kfId === k0.id && h?.side === "out" ? null : h))}
              onKeyDown={(e) => {
                const step = e.shiftKey ? 0.05 : e.altKey ? 0.005 : 0.02;
                let ndx = outH[0],
                  ndy = outH[1];
                if (e.key === "ArrowRight") ndx += step;
                else if (e.key === "ArrowLeft") ndx -= step;
                else if (e.key === "ArrowUp") ndy += step;
                else if (e.key === "ArrowDown") ndy -= step;
                else return;
                e.preventDefault();
                onHandleDrag(k0.id, "out", Math.max(0, Math.min(1, ndx)), ndy);
              }}
              className="cursor-grab active:cursor-grabbing focus:outline-none focus-visible:ring-1 focus-visible:ring-[#A78BFA]/60 rounded-full"
            >
              <circle cx={outPos[0]} cy={outPos[1]} r={9} fill="transparent" />
              <circle cx={outPos[0]} cy={outPos[1]} r={outSelected ? 3.5 : 3} fill={outSelected ? "#E9E0FF" : "#C4B2FF"} stroke="#A78BFA" strokeWidth={1} className="pointer-events-none" />
            </g>
          )}
          {isValueMode && (
            <g
              data-handle
              tabIndex={0}
              role="slider"
              aria-valuemin={0}
              aria-valuemax={1}
              aria-valuenow={Number(inH[0].toFixed(2))}
              aria-label={`In handle for ${track?.property ?? "curve"} at ${k1.time}ms`}
              onPointerDown={(e) => handlePointerDown(e, k1.id, "in")}
              onPointerEnter={() => setHoverHandle({ kfId: k1.id, side: "in" })}
              onPointerLeave={() => setHoverHandle((h) => (h?.kfId === k1.id && h?.side === "in" ? null : h))}
              onKeyDown={(e) => {
                const step = e.shiftKey ? 0.05 : e.altKey ? 0.005 : 0.02;
                let ndx = inH[0],
                  ndy = inH[1];
                if (e.key === "ArrowRight") ndx += step;
                else if (e.key === "ArrowLeft") ndx -= step;
                else if (e.key === "ArrowUp") ndy += step;
                else if (e.key === "ArrowDown") ndy -= step;
                else return;
                e.preventDefault();
                onHandleDrag(k1.id, "in", Math.max(0, Math.min(1, ndx)), ndy);
              }}
              className="cursor-grab active:cursor-grabbing focus:outline-none focus-visible:ring-1 focus-visible:ring-[#A78BFA]/60 rounded-full"
            >
              <circle cx={inPos[0]} cy={inPos[1]} r={9} fill="transparent" />
              <circle cx={inPos[0]} cy={inPos[1]} r={inSelected ? 3.5 : 3} fill={inSelected ? "#E9E0FF" : "#C4B2FF"} stroke="#A78BFA" strokeWidth={1} className="pointer-events-none" />
            </g>
          )}
        </svg>
      )}

      {/* Y-axis labels — value/all modes only (position/percentage reads); derived
          modes get unit captions instead ("progress / ms", "progress / ms²") */}
      {(isValueMode || isTrack) && [1, 0.5, 0].map((v) => (
        <div
          key={`yl-${v}`}
          className="absolute text-[10px] tabular-nums tracking-wide text-white/30 pointer-events-none select-none"
          style={{ left: 4, width: 22, top: yLabelFor(v), transform: "translateY(-50%)", textAlign: "right" }}
        >
          {v.toFixed(1)}
        </div>
      ))}
      {(isValueMode || isTrack) && domain.min < -0.05 && (
        <div className="absolute text-[10px] tabular-nums tracking-wide text-white/20 pointer-events-none select-none" style={{ left: 4, width: 22, top: yLabelFor(domain.min + 0.02), transform: "translateY(-50%)", textAlign: "right" }}>
          {domain.min.toFixed(1)}
        </div>
      )}
      {!isValueMode && !isTrack && (
        <div className="absolute text-[10px] tabular-nums tracking-wide text-white/25 pointer-events-none select-none" style={{ left: 4, top: PAD_T, transform: "translateY(-50%)" }}>
          {viewMode === "velocity" ? "progress / ms" : "progress / ms²"}
        </div>
      )}

      {/* X-axis labels — §17: 0/25/50/75/100% in bottom margin */}
      {[0, 0.25, 0.5, 0.75, 1].map((u) => (
        <div
          key={`xl-${u}`}
          className="absolute text-[10px] tabular-nums tracking-wide text-white/30 pointer-events-none select-none"
          style={{
            left: xLabelFor(u),
            bottom: 4,
            transform: u === 0 ? "none" : u === 1 ? "translateX(-100%)" : "translateX(-50%)",
          }}
        >
          {Math.round(u * 100)}%
        </div>
      ))}

      {/* Pair badge — contextual, top-right inside plot margin */}
      <div className="absolute right-2 top-1 text-[10px] tabular-nums tracking-wide text-white/25 pointer-events-none select-none">
        {isTrack
          ? `${sorted.length} keys · overview`
          : `pair ${activePairIndex + 1} · ${k0.time.toFixed(0)}→${k1.time.toFixed(0)} ms`}
      </div>
    </div>
  );
};

export default CurveGraph;
