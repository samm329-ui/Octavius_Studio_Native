"use client";

/**
 * audio-workspace.tsx — Octavius Studio Audio Editing Workspace
 * ─────────────────────────────────────────────────────────────────────────────
 * Reconstruction to the supplied reference geometry (1672 × 941 reference,
 * proportional CSS Grid, no absolute positioning):
 *
 *   Rail │  [180px library]  [minmax(600px,1fr) timeline/console]  [268–300px inspector]
 *        │   rows: ~205px timeline · 285px console · minmax(215px,1fr) bottom
 *        │
 *        │   library   — rows 1/3 (NOT into the bottom band)
 *        │   timeline  — row 1 (ROW 1 transport strip · ROW 2 editing toolbar ·
 *        │               ROW 3 ruler · ROW 4 track lanes, min 64px)
 *        │   console   — row 2 (console bar + EQ · Dynamics · Limiter · Stereo)
 *        │   inspector — rows 1/3 (chain list + selected-effect card, footer meter)
 *        │   bottom    — cols 1/4, row 3, full width under drawer/console/inspector
 *        │               mixer width = content width (capped) · analysis fills rest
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
import { useOrderedAudioTracks } from "./audio-workspace/use-workspace-track";
import { WS_PANEL } from "./audio-workspace/ws-theme";
import { useEngineSelector, useEngineDispatch } from "../engine/engine-provider";
import { selectSelection, selectDuration, selectNaturalEndMs } from "../engine/selectors";
import { engineStore } from "../engine/engine-core";
import { setZoom } from "../engine/commands";
import { fitZoom } from "../engine/time-scale";
import { installRangeEffectReconciler } from "../bridge/audio-range-effect-reconciler";
import {
  getRangeContext,
  deleteRange,
} from "../engine/audio-range-ops";

const PANEL = `${WS_PANEL} flex flex-col`;

export default function AudioWorkspace({
  sceneRef,
}: {
  sceneRef?: React.RefObject<SceneRef | null>;
}) {
  const { store } = useAudioEditor();
  const dispatch = useEngineDispatch();
  const audioTracks = useOrderedAudioTracks();
  // Mixer region sized to content: 94px per channel strip + clear divider +
  // 104px Master (capped, then it scrolls). Small track counts let the
  // Analysis region grow; many tracks cap the mixer. Never stretched.
  const mixerWidth = Math.min(940, Math.max(240, audioTracks.length * 96 + 140));
  const selection = useEngineSelector(selectSelection);
  const selectionKey = selection.join(",");

  // Undo/redo coherence for range effects (hydration replays included).
  useEffect(() => {
    installRangeEffectReconciler();
  }, []);

  // Initial workspace entry: fit the project to the timeline viewport.
  // Editing afterwards preserves the user's zoom (nothing re-fits).
  useEffect(() => {
    const s = engineStore.getState();
    const end = selectNaturalEndMs(s);
    const dur = selectDuration(s);
    dispatch(setZoom(fitZoom(Math.max(end, dur, 10000))));
    // eslint-disable-next-line react-hooks/exhaustive-deps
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
    <div className="flex-1 min-h-0 flex w-full bg-[#101116] text-[#E7E8EF] overflow-auto antialiased">
      {/* ── FAR-LEFT NAV RAIL (application-wide) ──────────────────────── */}
      <NavRail />

      {/* ── WORKSPACE GRID ─────────────────────────────────────────────── */}
      <div
        className="grid gap-2 p-2 flex-1 min-h-0 min-w-[1260px] h-full"
        style={{
          gridTemplateColumns: "188px minmax(0, 1fr) clamp(268px, 19vw, 296px)",
          gridTemplateRows: "minmax(205px, 0.28fr) minmax(280px, 0.365fr) minmax(215px, 1fr)",
        }}
      >
        {/* LEFT RESOURCE DRAWER — rows 1/3, never into the bottom band */}
        <div className={PANEL} style={{ gridRow: "1 / 3", gridColumn: "1" }}>
          <AudioBrowser />
        </div>

        {/* ROW 1 — TIMELINE (transport · toolbar · ruler · tracks) */}
        <div
          className={PANEL}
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

        {/* ROW 3 — BOTTOM WORKSPACE, FULL WIDTH (mixer sized to content · analysis fills the rest) */}
        <div
          className="grid gap-2 min-h-0 min-w-0"
          style={{
            gridRow: "3",
            gridColumn: "1 / 4",
            gridTemplateColumns: `${mixerWidth}px minmax(0, 1fr)`,
          }}
        >
          <MixerStrips />
          <AnalysisWorkspace />
        </div>
      </div>
    </div>
  );
}
