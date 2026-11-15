"use client";

/**
 * audio-workspace.tsx — Octavius Studio Audio Editing Workspace
 * ─────────────────────────────────────────────────────────────────────────────
 * Reconstruction to the supplied reference geometry (1672 × 941 reference,
 * proportional CSS Grid, no absolute positioning):
 *
 *   Rail │  [214px library]  [minmax(600px,1fr) timeline/console]  [286px inspector]
 *        │   rows: 255px timeline · 345px console · minmax(250px,1fr) bottom
 *        │
 *        │   library   — rows 1/3 (NOT into the bottom band)
 *        │   timeline  — row 1 (transport + toolbar + ruler + tracks)
 *        │   console   — row 2 (console bar + EQ · Dynamics · Limiter · Stereo · Out)
 *        │   inspector — rows 1/3 (effect chain + detail, meter footer)
 *        │   bottom    — cols 1/4, row 3, full width under drawer/console/inspector
 *        │               38% mixer · 62% analysis (5 fixed modules)
 *
 * One project state, one effect registry, one keyframe system, one native
 * DSP. Workspace UI state lives in audio-editor-store. Panel minimums win
 * over compression; below ~1280px / ~850px the workspace scrolls instead of
 * overlapping (spec §12.4).
 */

import React, { useEffect } from "react";
import type { SceneRef } from "../scene/scene.types";

import { NavRail } from "./audio-workspace/nav-rail";
import { AudioBrowser } from "./audio-workspace/audio-browser";
import { AudioTransportStrip } from "./audio-workspace/audio-transport-strip";
import { AudioEditorToolbar } from "./audio-workspace/audio-editor-toolbar";
import Timeline from "../timeline/timeline";
import { CoreConsole } from "./audio-workspace/core-console";
import { AudioInspector } from "./audio-workspace/audio-inspector";
import { MixerStrips } from "./audio-workspace/mixer-strips";
import { AnalysisWorkspace } from "./audio-workspace/analysis-workspace";
import {
  useAudioEditor,
  audioEditorStore,
} from "./audio-workspace/audio-editor-store";
import { useEngineSelector } from "../engine/engine-provider";
import { selectSelection } from "../engine/selectors";
import { installRangeEffectReconciler } from "../bridge/audio-range-effect-reconciler";
import {
  getRangeContext,
  deleteRange,
} from "../engine/audio-range-ops";

const PANEL =
  "bg-[#10111C] border border-[#292A3B] rounded-[10px] overflow-hidden min-h-0 min-w-0";

export default function AudioWorkspace({
  sceneRef,
}: {
  sceneRef?: React.RefObject<SceneRef | null>;
}) {
  const { store } = useAudioEditor();
  const selection = useEngineSelector(selectSelection);
  const selectionKey = selection.join(",");

  // Undo/redo coherence for range effects (hydration replays included).
  useEffect(() => {
    installRangeEffectReconciler();
  }, []);

  // Single selection context: any timeline selection change supersedes the
  // pinned track pick (mixer strips / console's channel selector re-pin it).
  useEffect(() => {
    if (selectionKey !== "") audioEditorStore.setSelectedTrackId(null);
  }, [selectionKey]);

  // Workspace-scoped shortcuts (never steal focus from text inputs).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable)
      ) {
        return;
      }
      if (e.key === "Escape") {
        const state = audioEditorStore.getState();
        if (state.rangeSelection != null || state.spectralSelection != null) {
          e.preventDefault();
          e.stopPropagation();
          store.clearSelection();
        }
        return;
      }
      if ((e.key === "Delete" || e.key === "Backspace") && getRangeContext()) {
        e.preventDefault();
        e.stopPropagation();
        deleteRange();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [store]);

  return (
    <div className="flex-1 min-h-0 flex w-full bg-[#090A12] text-foreground overflow-auto">
      {/* ── FAR-LEFT NAV RAIL (application-wide) ──────────────────────── */}
      <NavRail />

      {/* ── WORKSPACE GRID (reference geometry) ───────────────────────── */}
      <div
        className="grid gap-[5px] p-[5px] flex-1 min-h-0 min-w-[1260px] h-full"
        style={{
          gridTemplateColumns: "200px minmax(0, 1fr) 248px",
          gridTemplateRows: "minmax(180px, 0.27fr) minmax(300px, 0.365fr) minmax(220px, 1fr)",
        }}
      >
        {/* LEFT RESOURCE DRAWER — rows 1/3, never into the bottom band */}
        <div className={PANEL} style={{ gridRow: "1 / 3", gridColumn: "1" }}>
          <AudioBrowser />
        </div>

        {/* ROW 1 — TIMELINE (transport · toolbar · ruler · tracks) */}
        <div
          className={`${PANEL} flex flex-col`}
          style={{ gridRow: "1", gridColumn: "2" }}
        >
          <AudioTransportStrip />
          <AudioEditorToolbar />
          <div className="flex-1 min-h-0">
            <Timeline audioOnly />
          </div>
        </div>

        {/* ROW 2 — CHANNEL PROCESSING CONSOLE */}
        <div style={{ gridRow: "2", gridColumn: "2" }} className="min-h-0 min-w-0">
          <CoreConsole />
        </div>

        {/* RIGHT EFFECT INSPECTOR — rows 1/3 (chain + detail, footer meter) */}
        <div
          className={`${PANEL} flex flex-col`}
          style={{ gridRow: "1 / 3", gridColumn: "3" }}
        >
          <AudioInspector />
        </div>

        {/* ROW 3 — BOTTOM WORKSPACE, FULL WIDTH (mixer 38% · analysis 62%) */}
        <div
          className="grid gap-[6px] min-h-0 min-w-0"
          style={{
            gridRow: "3",
            gridColumn: "1 / 4",
            gridTemplateColumns: "minmax(480px, 38fr) minmax(0, 62fr)",
          }}
        >
          <MixerStrips />
          <AnalysisWorkspace />
        </div>
      </div>
    </div>
  );
}
