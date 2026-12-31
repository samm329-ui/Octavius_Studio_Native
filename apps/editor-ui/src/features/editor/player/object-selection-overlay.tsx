"use client";

/**
 * player/object-selection-overlay.tsx
 * Interactive AI Object Selection overlay rendered over video preview.
 * Under 400 lines per project rule.
 */

import React, { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { nanoid } from "../engine/engine-core";
import { invokeNative } from "../bridge/native-invoke";
import { useMaskDrawing } from "../panels/mask-drawing-context";
import { useEngineSelector } from "../engine/engine-provider";
import { selectCanvasSize, selectPlayheadTime } from "../engine/selectors";
import { dispatchEditorCommand } from "../bridge/dispatch-facade";
import { updateDetails, updateEffectParams } from "../engine/commands";
import type { Clip, ClipMasks, Mask } from "../engine/engine-core";
import { bytesToBase64 } from "../rotoscope/bridge/matte-plan";

type PromptPolarity = "positive" | "negative";

interface PromptPoint {
  id: string;
  nx: number;
  ny: number;
  polarity: PromptPolarity;
}

interface SegmentResult {
  confidence: number;
  boundsNorm: [number, number, number, number];
  matteDataUrl?: string;
  width?: number;
  height?: number;
  contourPoints?: [number, number][];
  alpha: Uint8Array;
  projectEpoch: string;
  revision: number;
  decodedPtsMs: number;
}

export const ObjectSelectionOverlay: React.FC = () => {
  const { isObjectSelectionMode, objectSelectionClipId, objectSelectionEffectId, exitObjectSelectionMode } = useMaskDrawing();
  const canvas = useEngineSelector(selectCanvasSize);
  const playheadTime = useEngineSelector(selectPlayheadTime);
  const projectId = useEngineSelector((s) => s.id);
  const svgRef = useRef<SVGSVGElement>(null);

  const [activePolarity, setActivePolarity] = useState<PromptPolarity>("positive");
  const [prompts, setPrompts] = useState<PromptPoint[]>([]);
  const [segResult, setSegResult] = useState<SegmentResult | null>(null);
  const [isInferring, setIsInferring] = useState(false);
  const [statusMsg, setStatusMsg] = useState("Click on subject to select it (+) or exclude (-)");
  // Monotonic request id — rapid clicks fire overlapping segmentations; only the
  // newest may swap segResult in.
  const segReqRef = useRef(0);

  const clip = useEngineSelector((s) => {
    const clips = (s as { clips?: Record<string, { details?: { masks?: ClipMasks } }> }).clips;
    return objectSelectionClipId ? (clips?.[objectSelectionClipId] as Clip | undefined) ?? null : null;
  });

  // Invalidate pending inference before a changed owner or frame can be used.
  useLayoutEffect(() => {
    ++segReqRef.current;
    setPrompts([]);
    setSegResult(null);
    setIsInferring(false);
    setStatusMsg("Click on subject to select it (+) or exclude (-)");
    return () => { ++segReqRef.current; };
  }, [isObjectSelectionMode, objectSelectionClipId, objectSelectionEffectId, projectId, playheadTime, clip]);

  const svgToNorm = useCallback((e: React.MouseEvent): { nx: number; ny: number } | null => {
    if (!svgRef.current) return null;
    const r = svgRef.current.getBoundingClientRect();
    return {
      nx: Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)),
      ny: Math.max(0, Math.min(1, (e.clientY - r.top) / r.height)),
    };
  }, []);

  const runSegmentation = useCallback(async (pts: PromptPoint[]) => {
    if (!objectSelectionClipId || pts.length === 0) return;
    const req = ++segReqRef.current;
    setSegResult(null);
    setIsInferring(true);
    setStatusMsg("Segmenting selection…");
    try {
      const res = await (invokeNative as <T>(cmd: string, args: Record<string, unknown>) => Promise<T> | null)<{
        confidence: number;
        boundsNorm: [number, number, number, number];
        width?: number;
        height?: number;
        matteR8?: number[];
        contourPoints?: [number, number][];
        projectEpoch: string;
        revision: number;
        decodedPtsMs: number;
      }>("octavius_mask_segment_frame", {
        clipId: objectSelectionClipId,
        maskId: null,
        timeMs: playheadTime,
        prompts: pts.map((p) => ({
          type: "point",
          position: [p.nx, p.ny],
          polarity: p.polarity,
        })),
      });

      if (req !== segReqRef.current) {
        // A newer click superseded this request — drop it silently; its
        // result would paint the wrong matte over the current prompts.
        return;
      }

      if (res && res.matteR8 && res.width && res.height &&
          res.matteR8.length === res.width * res.height && Number.isFinite(res.decodedPtsMs)) {
        let matteUrl: string | undefined;
        if (res.matteR8 && res.width && res.height && res.width > 0 && res.height > 0) {
          const cvs = document.createElement("canvas");
          cvs.width = res.width;
          cvs.height = res.height;
          const ctx = cvs.getContext("2d");
          if (ctx) {
            const img = ctx.createImageData(res.width, res.height);
            for (let i = 0; i < res.matteR8.length; i++) {
              const a = res.matteR8[i];
              img.data[i * 4] = 99;
              img.data[i * 4 + 1] = 102;
              img.data[i * 4 + 2] = 241;
              img.data[i * 4 + 3] = Math.round(a * 0.6);
            }
            ctx.putImageData(img, 0, 0);
            matteUrl = cvs.toDataURL("image/png");
          }
        }
        setSegResult({
          confidence: res.confidence,
          boundsNorm: res.boundsNorm,
          matteDataUrl: matteUrl,
          width: res.width,
          height: res.height,
          contourPoints: res.contourPoints,
          alpha: Uint8Array.from(res.matteR8),
          projectEpoch: res.projectEpoch,
          revision: res.revision,
          decodedPtsMs: res.decodedPtsMs,
        });
        setStatusMsg(`Object segmented · confidence ${Math.round(res.confidence * 100)}% · Click Confirm or refine`);
      } else {
        setStatusMsg("Segmentation returned no valid matte");
      }
    } catch (err) {
      console.warn("Segmentation error:", err);
      // An error is not a success: never invite the user to Confirm a stale or
      // absent matte.
      if (req === segReqRef.current) {
        setStatusMsg(`Segmentation failed: ${err instanceof Error ? err.message : String(err)}`);
      }
    } finally {
      if (req === segReqRef.current) {
        setIsInferring(false);
      }
    }
  }, [objectSelectionClipId, playheadTime]);

  const handleSvgClick = useCallback((e: React.MouseEvent) => {
    e.stopPropagation();
    const coords = svgToNorm(e);
    if (!coords) return;
    const pt: PromptPoint = { id: nanoid(), nx: coords.nx, ny: coords.ny, polarity: activePolarity };
    const next = [...prompts, pt];
    setPrompts(next);
    void runSegmentation(next);
  }, [activePolarity, prompts, runSegmentation, svgToNorm]);

  const removePrompt = useCallback((id: string) => {
    const next = prompts.filter((p) => p.id !== id);
    setPrompts(next);
    if (next.length > 0) void runSegmentation(next);
    else {
      ++segReqRef.current;
      setIsInferring(false);
      setSegResult(null);
      setStatusMsg("Click on subject to select it");
    }
  }, [prompts, runSegmentation]);

  const handleConfirm = useCallback(async () => {
    if (!objectSelectionClipId || !segResult || !prompts.some((p) => p.polarity === "positive")) return;
    if (isInferring) return;
    const request = ++segReqRef.current;
    setIsInferring(true);
    setStatusMsg("Saving selection matte…");
    try {
    const stored = await (invokeNative as <T>(cmd: string, args: Record<string, unknown>) => Promise<T> | null)<{
      setId: string; version: number; width: number; height: number; ptsUs: number;
    }>("octavius_mask_store_selection_matte", { input: {
      clipId: objectSelectionClipId, projectEpoch: segResult.projectEpoch,
      revision: segResult.revision, width: segResult.width, height: segResult.height,
      ptsUs: Math.round(segResult.decodedPtsMs * 1000), dataBase64: bytesToBase64(segResult.alpha),
    } });
    if (request !== segReqRef.current) return;
    if (!stored) throw new Error("Native matte storage is unavailable");
    if (!clip) throw new Error("Selection clip no longer exists");
    const cw = canvas.width;
    const ch = canvas.height;

    let points: Mask["points"] = [];
    if (segResult?.contourPoints && segResult.contourPoints.length >= 3) {
      points = segResult.contourPoints.map((pt, i) => ({
        id: `pt_${nanoid().slice(0, 6)}_${i}`,
        x: Math.round(pt[0] * cw),
        y: Math.round(pt[1] * ch),
      }));
    } else if (segResult) {
      const [x0n, y0n, x1n, y1n] = segResult.boundsNorm;
      points = [
        { id: nanoid(), x: x0n * cw, y: y0n * ch },
        { id: nanoid(), x: x1n * cw, y: y0n * ch },
        { id: nanoid(), x: x1n * cw, y: y1n * ch },
        { id: nanoid(), x: x0n * cw, y: y1n * ch },
      ];
    }

    const maskId = nanoid();
    const newMask: Mask = {
      id: maskId,
      name: "Object Selection (AI)",
      enabled: true,
      type: "custom",
      shape: "polygon",
      centerX: cw * 0.5,
      centerY: ch * 0.5,
      radiusX: cw * 0.25,
      radiusY: ch * 0.25,
      x: points[0]?.x ?? 0,
      y: points[0]?.y ?? 0,
      width: cw * 0.5,
      height: ch * 0.5,
      cornerRadius: 0,
      points,
      closed: true,
      feather: 0,
      opacity: 100,
      expansion: 0,
      inverted: false,
      matteSetId: stored.setId,
      matteVersion: stored.version,
      matteStorage: "native",
      matteWidth: stored.width,
      matteHeight: stored.height,
      matteFormat: "r8",
      matteAlpha: "coverage",
      mattePtsUs: stored.ptsUs,
      matteTimeDomain: "source",
      missingMatte: "fail",
      promptPoints: prompts.map((p) => ({
        id: p.id,
        x: Math.round(p.nx * cw),
        y: Math.round(p.ny * ch),
        positive: p.polarity === "positive",
      })),
    };

    let committed: boolean | null;
    if (objectSelectionEffectId) {
      const effect = clip.appliedEffects?.find((e) => e.id === objectSelectionEffectId);
      if (!effect) throw new Error("Selection effect no longer exists");
      const cur = effect.params?.effectMasks as ClipMasks | undefined;
      committed = await dispatchEditorCommand(updateEffectParams(objectSelectionClipId, effect.id, {
        ...effect.params, effectMasks: { masks: [...(cur?.masks ?? []), newMask], activeMaskId: maskId },
      }));
    } else {
      const cur = (clip.details?.masks as ClipMasks | undefined) ?? { masks: [], activeMaskId: null };
      committed = await dispatchEditorCommand(updateDetails(objectSelectionClipId, {
        masks: { masks: [...cur.masks, newMask], activeMaskId: maskId },
      }));
    }
    if (committed !== true) throw new Error("Selection mask was not committed to the project");
    // Refresh the native provider after the project command installs the reference.
    try {
      await invokeNative<boolean>("octavius_matte_preview_sync", { force: true });
    } catch (err) {
      console.warn("Matte preview sync failed:", err);
    }
    exitObjectSelectionMode();
    } catch (err) {
      if (request === segReqRef.current) setStatusMsg(`Saving matte failed: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      if (request === segReqRef.current) setIsInferring(false);
    }
  }, [objectSelectionClipId, objectSelectionEffectId, prompts, segResult, canvas.width, canvas.height, clip, isInferring, exitObjectSelectionMode]);

  useEffect(() => {
    if (!isObjectSelectionMode) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") { ++segReqRef.current; exitObjectSelectionMode(); }
      if (e.key === "Enter") handleConfirm();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [isObjectSelectionMode, exitObjectSelectionMode, handleConfirm]);

  if (!isObjectSelectionMode) return null;
  const w = canvas.width;
  const h = canvas.height;
  const hasPos = prompts.some((p) => p.polarity === "positive");

  return (
    <svg
      ref={svgRef}
      className="absolute inset-0"
      style={{ width: "100%", height: "100%", overflow: "hidden", pointerEvents: "auto", cursor: isInferring ? "wait" : "crosshair", zIndex: 10000 }}
      viewBox={`0 0 ${w} ${h}`}
      onClick={handleSvgClick}
    >
      <rect x={0} y={0} width={w} height={h} fill="rgba(0,0,0,0.3)" />

      {segResult?.matteDataUrl && (
        <image href={segResult.matteDataUrl} x={0} y={0} width={w} height={h} preserveAspectRatio="none" opacity={0.85} />
      )}

      {segResult && (
        <rect
          x={segResult.boundsNorm[0] * w}
          y={segResult.boundsNorm[1] * h}
          width={(segResult.boundsNorm[2] - segResult.boundsNorm[0]) * w}
          height={(segResult.boundsNorm[3] - segResult.boundsNorm[1]) * h}
          fill="none"
          stroke="#818cf8"
          strokeWidth={2}
          strokeDasharray="4 2"
          rx={4}
        />
      )}

      {prompts.map((pt) => {
        const cx = pt.nx * w;
        const cy = pt.ny * h;
        const col = pt.polarity === "positive" ? "#34d399" : "#f87171";
        return (
          <g key={pt.id} onClick={(e) => { e.stopPropagation(); removePrompt(pt.id); }} style={{ cursor: "pointer" }}>
            <circle cx={cx} cy={cy} r={11} fill={col} opacity={0.9} stroke="white" strokeWidth={2} />
            <text x={cx} y={cy + 4} textAnchor="middle" fill="white" fontSize={12} fontWeight="bold">
              {pt.polarity === "positive" ? "+" : "−"}
            </text>
          </g>
        );
      })}

      <rect x={0} y={0} width={w} height={32} fill="rgba(0,0,0,0.8)" />
      <text x={12} y={20} fill="#818cf8" fontSize={11} fontFamily="system-ui" fontWeight="700">Object Selection (AI)</text>
      <text x={w / 2} y={20} textAnchor="middle" fill="rgba(255,255,255,0.8)" fontSize={11} fontFamily="system-ui">{isInferring ? "Segmenting…" : statusMsg}</text>

      <rect x={0} y={h - 40} width={w} height={40} fill="rgba(0,0,0,0.85)" />

      <g onClick={(e) => { e.stopPropagation(); setActivePolarity("positive"); }} style={{ cursor: "pointer" }}>
        <rect x={10} y={h - 34} width={76} height={28} rx={5} fill={activePolarity === "positive" ? "rgba(52,211,153,0.3)" : "rgba(255,255,255,0.08)"} stroke={activePolarity === "positive" ? "#34d399" : "transparent"} />
        <text x={48} y={h - 16} textAnchor="middle" fill={activePolarity === "positive" ? "#34d399" : "white"} fontSize={11} fontWeight="600">+ Include</text>
      </g>

      <g onClick={(e) => { e.stopPropagation(); setActivePolarity("negative"); }} style={{ cursor: "pointer" }}>
        <rect x={94} y={h - 34} width={76} height={28} rx={5} fill={activePolarity === "negative" ? "rgba(248,113,113,0.3)" : "rgba(255,255,255,0.08)"} stroke={activePolarity === "negative" ? "#f87171" : "transparent"} />
        <text x={132} y={h - 16} textAnchor="middle" fill={activePolarity === "negative" ? "#f87171" : "white"} fontSize={11} fontWeight="600">− Exclude</text>
      </g>

      {prompts.length > 0 && (
        <g onClick={(e) => { e.stopPropagation(); ++segReqRef.current; setIsInferring(false); setPrompts([]); setSegResult(null); setStatusMsg("Click on subject to select it"); }} style={{ cursor: "pointer" }}>
          <rect x={178} y={h - 34} width={56} height={28} rx={5} fill="rgba(255,255,255,0.08)" />
          <text x={206} y={h - 16} textAnchor="middle" fill="#94a3b8" fontSize={11}>Clear</text>
        </g>
      )}

      <g onClick={(e) => { e.stopPropagation(); ++segReqRef.current; exitObjectSelectionMode(); }} style={{ cursor: "pointer" }}>
        <rect x={w - 170} y={h - 34} width={76} height={28} rx={5} fill="rgba(255,255,255,0.08)" />
        <text x={w - 132} y={h - 16} textAnchor="middle" fill="#94a3b8" fontSize={11}>Cancel</text>
      </g>

      {hasPos && segResult && !isInferring && (
        <g onClick={(e) => { e.stopPropagation(); handleConfirm(); }} style={{ cursor: "pointer" }}>
          <rect x={w - 86} y={h - 34} width={78} height={28} rx={5} fill="rgba(129,140,248,0.3)" stroke="#818cf8" strokeWidth={1.5} />
          <text x={w - 47} y={h - 16} textAnchor="middle" fill="#818cf8" fontSize={11} fontWeight="700">Confirm</text>
        </g>
      )}
    </svg>
  );
};

export default ObjectSelectionOverlay;
