"use client";

/**
 * analysis-measure.ts — data hooks for the Analysis dock.
 * LIVE: post-rack SessionTap subscription. OFFLINE: full-file native analyze.
 */

import { useCallback, useEffect, useState } from "react";
import { audioAnalysisEngine } from "../audio-analysis-engine";
import {
  finiteOrNull,
  nativeAudioAnalysisClient,
  type AnalysisSpectrum,
} from "../../bridge/native-audio-analysis-client";

export function useLiveMeters(clipId: string | null) {
  const [frame, setFrame] = useState<{
    hasSignal: boolean;
    correlation: number | null;
    stereoWidth: number | null;
    leftDb: number | null;
    rightDb: number | null;
    leftRmsDb: number | null;
    rightRmsDb: number | null;
    rmsDb: number | null;
    spectrum: Float32Array | null;
    /** Hz per bin for the live tap spectrum (bin 1 frequency). */
    spectrumBinHz: number | null;
    wave: Float32Array | null;
  }>({
    hasSignal: false,
    correlation: null,
    stereoWidth: null,
    leftDb: null,
    rightDb: null,
    leftRmsDb: null,
    rightRmsDb: null,
    rmsDb: null,
    spectrum: null,
    spectrumBinHz: null,
    wave: null,
  });

  useEffect(() => {
    if (!clipId) {
      setFrame({
        hasSignal: false,
        correlation: null,
        stereoWidth: null,
        leftDb: null,
        rightDb: null,
        leftRmsDb: null,
        rightRmsDb: null,
        rmsDb: null,
        spectrum: null,
        spectrumBinHz: null,
        wave: null,
      });
      return;
    }
    return audioAnalysisEngine.subscribe(clipId, (f: any) => {
      if (!f?.hasSignal) {
        setFrame((prev) => ({ ...prev, hasSignal: false }));
        return;
      }
      setFrame({
        hasSignal: true,
        correlation:
          typeof f.correlation === "number" && Number.isFinite(f.correlation) ? f.correlation : null,
        stereoWidth:
          typeof f.stereoWidth === "number" && Number.isFinite(f.stereoWidth) ? f.stereoWidth : null,
        leftDb: finiteOrNull(f.wetLPeakDb) ?? finiteOrNull(f.wetPeakDb),
        rightDb: finiteOrNull(f.wetRPeakDb) ?? finiteOrNull(f.wetPeakDb),
        leftRmsDb: finiteOrNull(f.wetLRmsDb),
        rightRmsDb: finiteOrNull(f.wetRRmsDb),
        rmsDb: finiteOrNull(f.wetRmsDb),
        spectrum: f.wetSpec ?? null,
        spectrumBinHz: finiteOrNull(f.spectrumBinHz),
        wave: f.wetWave ?? null,
      });
    });
  }, [clipId]);
  return frame;
}

export interface OfflineReport {
  integratedLufs: number | null;
  shortTermLufs: number | null;
  momentaryLufs: number | null;
  lra: number | null;
  truePeakDbtp: number | null;
  peakDb: number | null;
  sampleRate: number | null;
  correlation: number | null;
  width: number | null;
  balance: number | null;
  spectrum: AnalysisSpectrum | null;
  durationSecs: number;
}

/* ── Shared offline-analysis singleton ───────────────────────────────
 * The bottom Output module and the Analysis dock both read BS.1770 /
 * true-peak numbers for the same clip. A native full-file analysis is
 * expensive, so exactly ONE measurement per nativePath exists at a
 * time, shared by every subscriber. */

interface SharedEntry {
  path: string;
  report: OfflineReport | null;
  error: string | null;
  busy: boolean;
  listeners: Set<() => void>;
}

let shared: SharedEntry | null = null;

async function runMeasure(entry: SharedEntry): Promise<void> {
  const nativePath = entry.path;
  entry.busy = true;
  entry.error = null;
  entry.listeners.forEach((l) => l());
  try {
    const result = await nativeAudioAnalysisClient.analyze(nativePath, {
      loudness: true,
      truePeak: true,
      stereo: true,
      detection: false,
      spectrumFftSize: 4096,
      spectrumPositionSec: null,
    });
    if (!result) {
      entry.error = "Native analyzer returned nothing (off-shell?).";
      entry.report = null;
      return;
    }
    entry.report = {
      integratedLufs: finiteOrNull(result.loudness?.integratedLufs),
      shortTermLufs: finiteOrNull(result.loudness?.shortTermLufs),
      momentaryLufs: finiteOrNull(result.loudness?.momentaryLufs),
      lra: finiteOrNull(result.loudness?.loudnessRangeLu),
      truePeakDbtp: finiteOrNull(result.truePeak?.peakDbtp),
      peakDb: finiteOrNull(result.levels?.peakDb),
      sampleRate: result.sampleRate ?? null,
      correlation: finiteOrNull(result.stereo?.correlation),
      width: finiteOrNull(result.stereo?.width),
      balance: finiteOrNull(result.stereo?.balance),
      spectrum: result.spectrum ?? null,
      durationSecs: result.durationSecs,
    };
    entry.error = null;
  } catch (e) {
    entry.error = e instanceof Error ? e.message : String(e);
    entry.report = null;
  } finally {
    entry.busy = false;
    entry.listeners.forEach((l) => l());
  }
}

export function useOfflineAnalysis(nativePath: string | null) {
  const [, setTick] = useState(0);
  const bump = useCallback(() => setTick((v) => v + 1), []);

  useEffect(() => {
    if (!nativePath) return;
    if (shared?.path === nativePath) {
      const entry = shared;
      entry.listeners.add(bump);
      return () => {
        entry.listeners.delete(bump);
      };
    }
    const entry: SharedEntry = {
      path: nativePath,
      report: null,
      error: null,
      busy: false,
      listeners: new Set([bump]),
    };
    shared = entry;
    void runMeasure(entry);
    return () => {
      entry.listeners.delete(bump);
    };
  }, [nativePath, bump]);

  const measure = useCallback(async () => {
    if (!nativePath) {
      return null;
    }
    const entry: SharedEntry = {
      path: nativePath,
      report: null,
      error: null,
      busy: false,
      listeners: new Set([bump]),
    };
    shared = entry;
    await runMeasure(entry);
    return entry.report;
  }, [nativePath, bump]);

  const active = shared?.path === nativePath ? shared : null;
  return {
    report: active?.report ?? null,
    busy: active?.busy ?? false,
    error: active?.error ?? null,
    measure,
  };
}