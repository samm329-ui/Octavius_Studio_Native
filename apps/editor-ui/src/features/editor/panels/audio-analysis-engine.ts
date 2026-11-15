"use client";

/**
 * audio-analysis-engine.ts — THE single source of audio measurement.
 *
 * Architecture (native-authority):
 *   Rust AudioSession::tap ──▶ AudioAnalysisEngine ──▶ AudioAnalysisFrame ──▶ graphs
 *
 * Rules enforced here:
 *   1. The engine owns ALL measurement reads. Graph components MUST NOT call
 *      any audio API directly — they receive an AudioAnalysisFrame.
 *   2. Exactly ONE requestAnimationFrame loop drives every subscriber, across
 *      every clipId. There is never one rAF per visible graph.
 *   3. The measurement is the NATIVE session mix (`octavius_audio_session_tap`):
 *      post-rack, post-fade, post-master-volume. TypeScript owns no Web Audio
 *      graph and creates no AudioContext / AnalyserNode anywhere.
 *   4. The frame is a MEASUREMENT of the real processed signal — nothing here
 *      is derived from effect parameters.
 *
 * The native tap is a MIX measurement: it has no pre-rack (dry) branch and no
 * per-effect boundary taps. The dry-branch fields stay `null` rather than
 * being faked.
 */

import { isNativeShell } from "../bridge/native-event-bridge";
import { NativeAudioUnsupportedError } from "../bridge/native-audio-errors";
import {
  nativeAudioTransport,
  type NativeSessionTap,
  type NativeWaveColumn,
} from "../bridge/native-audio-transport";

export interface AudioAnalysisFrame {
  /** Time-domain samples in [-1, 1]. Persistent buffer — draw synchronously in the listener. */
  dryWave: Float32Array | null;
  wetWave: Float32Array | null;
  /** Frequency magnitude in dB (getFloatFrequencyData). Persistent buffer. */
  drySpec: Float32Array | null;
  wetSpec: Float32Array | null;
  /** Hz per bin for wetSpec (bin 1 frequency). Feeds the shared log-frequency axis. */
  spectrumBinHz: number | null;

  dryPeakDb: number | null;
  wetPeakDb: number | null;
  dryRmsDb: number | null;
  wetRmsDb: number | null;

  /**
   * Rough level difference between the complete-rack wet and the dry input.
   * Labeled ONLY as "rack level delta" — it is NOT compressor gain reduction.
   * The native tap exposes no dry branch, so this is null.
   */
  dryWetLevelDeltaDb: number | null;

  // --- M2A: per-channel (stereo-field) measurement ---
  dryLWave: Float32Array | null;
  dryRWave: Float32Array | null;
  wetLWave: Float32Array | null;
  wetRWave: Float32Array | null;
  dryLRmsDb: number | null;
  dryRRmsDb: number | null;
  wetLRmsDb: number | null;
  wetRRmsDb: number | null;
  /** Inter-channel correlation (-1..1), from the post-rack wet signal. */
  correlation: number | null;
  /** Stereo width (0 = mono .. ~1 = wide), from the post-rack wet signal. */
  stereoWidth: number | null;
  /** Per-channel peak dB (post-rack). */
  wetLPeakDb: number | null;
  wetRPeakDb: number | null;
  /** Whether the native session transport is armed (null = unknown). */
  playing: boolean | null;

  sampleRate: number | null;
  /** Display range of the float-frequency data, from the analyser node. */
  minDb: number;
  maxDb: number;

  /** True when at least one tap shows actual signal above the noise floor. */
  hasSignal: boolean;
}

type Listener = (frame: AudioAnalysisFrame) => void;

interface ClipState {
  listeners: Set<Listener>;
  lastFrame: AudioAnalysisFrame;
}

function emptyFrame(): AudioAnalysisFrame {
  return {
    dryWave: null,
    wetWave: null,
    drySpec: null,
    wetSpec: null,
    spectrumBinHz: null,
    dryPeakDb: null,
    wetPeakDb: null,
    dryRmsDb: null,
    wetRmsDb: null,
    dryWetLevelDeltaDb: null,
    dryLWave: null,
    dryRWave: null,
    wetLWave: null,
    wetRWave: null,
    dryLRmsDb: null,
    dryRRmsDb: null,
    wetLRmsDb: null,
    wetRRmsDb: null,
    correlation: null,
    stereoWidth: null,
    wetLPeakDb: null,
    wetRPeakDb: null,
    playing: null,
    sampleRate: null,
    minDb: -100,
    maxDb: -30,
    hasSignal: false,
  };
}

/** Native tap cadence. 20 Hz is smooth on screen and cheap on IPC. */
const TAP_INTERVAL_MS = 50;
/** Hard cap on one tap round-trip. A stalled IPC must never freeze the
 *  graphs — on timeout the tap reports unavailable and emits an empty frame,
 *  exactly like any other native failure mode. */
const TAP_TIMEOUT_MS = 1000;
const TAP_FRAMES = 2048;
const TAP_COLUMNS = 256;
const TAP_FFT = 1024;

function finiteOrNull(value: number | null | undefined): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

/** Interleave `[min,max]` columns into a drawable time-domain envelope. */
function columnsToWave(columns: NativeWaveColumn[] | null | undefined): Float32Array | null {
  if (!columns || columns.length === 0) return null;
  const out = new Float32Array(columns.length * 2);
  for (let i = 0; i < columns.length; i++) {
    out[i * 2] = columns[i][0];
    out[i * 2 + 1] = columns[i][1];
  }
  return out;
}

/** Map one native session tap into the UI frame contract. */
function frameFromTap(tap: NativeSessionTap): AudioAnalysisFrame {
  const wetL = columnsToWave(tap.left);
  const wetR = columnsToWave(tap.right);
  const wetSpec = tap.spectrumDb
    ? Float32Array.from(tap.spectrumDb, (db) => (Number.isFinite(db) ? db : -100))
    : null;
  const spectrumBinHz =
    typeof tap.spectrumBinHz === "number" && Number.isFinite(tap.spectrumBinHz) && tap.spectrumBinHz > 0
      ? tap.spectrumBinHz
      : null;
  return {
    // The native tap is the MIX (post-rack). There is no dry branch.
    dryWave: null,
    // A mono-summed envelope is the mix's visible waveform.
    wetWave: wetL ?? wetR,
    drySpec: null,
    wetSpec,
    spectrumBinHz,
    dryPeakDb: null,
    wetPeakDb: finiteOrNull(tap.peakDb),
    dryRmsDb: null,
    wetRmsDb: finiteOrNull(tap.rmsDb),
    dryWetLevelDeltaDb: null,
    dryLWave: null,
    dryRWave: null,
    wetLWave: wetL,
    wetRWave: wetR,
    dryLRmsDb: null,
    dryRRmsDb: null,
    wetLRmsDb: finiteOrNull(tap.leftRmsDb),
    wetRRmsDb: finiteOrNull(tap.rightRmsDb),
    correlation: finiteOrNull(tap.correlation),
    stereoWidth: finiteOrNull(tap.stereoWidth),
    wetLPeakDb: finiteOrNull(tap.leftPeakDb),
    wetRPeakDb: finiteOrNull(tap.rightPeakDb),
    playing: typeof tap.playing === "boolean" ? tap.playing : null,
    sampleRate: Number.isFinite(tap.sampleRate) ? tap.sampleRate : null,
    minDb: -100,
    maxDb: 0,
    hasSignal: tap.hasSignal,
  };
}

class AudioAnalysisEngine {
  private states = new Map<string, ClipState>();
  private raf = 0;
  private running = false;
  private lastTapAt = 0;
  private pendingTap = false;
  private reportedUnsupported = new Set<string>();

  /**
   * Receives documented native capability gaps (e.g. per-effect live
   * telemetry). Defaults to a single loud console report per code.
   */
  onUnsupported: (error: NativeAudioUnsupportedError) => void = (error) => {
    if (this.reportedUnsupported.has(error.code)) return;
    this.reportedUnsupported.add(error.code);
    console.warn(`[audio-analysis] ${error.code}: ${error.message}`);
  };

  private reportUnsupported(error: NativeAudioUnsupportedError): void {
    try {
      this.onUnsupported(error);
    } catch {
      /* never let reporting break metering */
    }
  }

  /** Race a promise against a hard timeout (rejects with `timeoutValue`). */
  private withTimeout<T>(promise: Promise<T>, ms: number, onTimeout: () => Error): Promise<T> {
    return new Promise<T>((resolve, reject) => {
      const timer = setTimeout(() => reject(onTimeout()), ms);
      promise.then(
        (v) => {
          clearTimeout(timer);
          resolve(v);
        },
        (e) => {
          clearTimeout(timer);
          reject(e);
        },
      );
    });
  }

  /** Subscribe a graph to a clip's measured frames. Returns an unsubscribe fn. */
  subscribe(clipId: string, cb: Listener): () => void {
    if (typeof window === "undefined") return () => undefined;
    let st = this.states.get(clipId);
    if (!st) {
      st = { listeners: new Set(), lastFrame: emptyFrame() };
      this.states.set(clipId, st);
    }
    st.listeners.add(cb);
    // Paint immediately with the last known frame so there is no one-frame gap.
    cb(st.lastFrame);
    this.ensureRunning();
    return () => this.unsubscribe(clipId, cb);
  }

  private unsubscribe(clipId: string, cb: Listener): void {
    const st = this.states.get(clipId);
    if (!st) return;
    st.listeners.delete(cb);
    if (st.listeners.size === 0) this.states.delete(clipId);
    if (this.states.size === 0) this.stop();
  }

  private ensureRunning(): void {
    if (this.running) return;
    if (typeof requestAnimationFrame === "undefined") return;
    this.running = true;
    this.lastTapAt = 0;
    this.raf = requestAnimationFrame(this.tick);
  }

  private stop(): void {
    this.running = false;
    if (this.raf) cancelAnimationFrame(this.raf);
    this.raf = 0;
  }

  private tick = (): void => {
    if (!this.running) return;
    const now = typeof performance !== "undefined" ? performance.now() : Date.now();
    if (!this.pendingTap && now - this.lastTapAt >= TAP_INTERVAL_MS) {
      this.lastTapAt = now;
      void this.fetchTap();
    }
    if (this.states.size > 0 && typeof requestAnimationFrame !== "undefined") {
      this.raf = requestAnimationFrame(this.tick);
    } else {
      this.running = false;
    }
  };

  private async fetchTap(): Promise<void> {
    this.pendingTap = true;
    try {
      if (!isNativeShell()) {
        this.reportUnsupported(
          new NativeAudioUnsupportedError(
            "no-session",
            "live audio analysis requires the native Tauri audio session"
          )
        );
        this.emitFrame(emptyFrame());
        return;
      }
      const tap = await this.withTimeout(
        nativeAudioTransport.sessionTap({
          frames: TAP_FRAMES,
          columns: TAP_COLUMNS,
          fftSize: TAP_FFT,
        }),
        TAP_TIMEOUT_MS,
        () =>
          new NativeAudioUnsupportedError(
            "tap-timeout",
            `native audio tap did not answer within ${TAP_TIMEOUT_MS} ms`
          ),
      );
      if (!tap) {
        this.reportUnsupported(
          new NativeAudioUnsupportedError(
            "no-session",
            "no native audio session is active for live analysis"
          )
        );
        this.emitFrame(emptyFrame());
        return;
      }
      this.emitFrame(frameFromTap(tap));
    } catch (error) {
      this.reportUnsupported(
        error instanceof NativeAudioUnsupportedError
          ? error
          : new NativeAudioUnsupportedError(
              "no-session",
              `native audio tap failed: ${error instanceof Error ? error.message : String(error)}`
            )
      );
      this.emitFrame(emptyFrame());
    } finally {
      this.pendingTap = false;
    }
  }

  private emitFrame(frame: AudioAnalysisFrame): void {
    for (const st of this.states.values()) {
      st.lastFrame = frame;
      st.listeners.forEach((l) => l(frame));
    }
  }
}

export const audioAnalysisEngine = new AudioAnalysisEngine();