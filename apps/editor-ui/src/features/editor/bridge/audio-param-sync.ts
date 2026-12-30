import { getAudioSessionToken } from "./audio-session-owner";
import { getProjectSwitchGeneration, isProjectSwitchInProgress } from "./project-switch";
/**
 * bridge/audio-param-sync.ts
 * ─────────────────────────────────────────────────────────────────────────────
 * Phase 3: Coalesced native audio parameter synchronization.
 *
 * Bridges UI sliders/knobs/inputs and automation keyframes to the native
 * audio session (`sessionSetEffectParam`, `sessionSetClipVolume`,
 * `sessionSetClipKeyframes`) without full session recreation.
 *
 * KEY GUARANTEES:
 * 1. Frame coalescing: rapid pointermove events (up to 120Hz) are coalesced
 *    to at most one native IPC per frame per parameter.
 * 2. Monotonic revision tracking: out-of-order IPC responses cannot overwrite
 *    newer values.
 * 3. Freshness alignment: successful live parameter updates advance
 *    `markNativeAudioSessionCurrent()`, preventing `ensureFreshBuffer()` from
 *    executing a disruptive full-session `sessionCreate("")` on play.
 * 4. Non-blocking & graceful: fails closed / silently off-shell or before
 *    initial session creation, without throwing or degrading the UI.
 */

import { nativeAudioTransport, type NativeAudioTransport } from "./native-audio-transport";
import { isNativeShell } from "./native-event-bridge";
import { pvLog } from "./preview-diag";
import { markNativeAudioSessionCurrent, markNativeAudioStale } from "../player/native-audio-driver";
import { toast } from "sonner";

export interface AudioParamUpdate {
  type: "effect-param";
  clipId: string;
  effectId: string;
  param: string;
  value: number;
}

export interface AudioClipVolumeUpdate {
  type: "clip-volume";
  clipId: string;
  volumePct: number;
}

export interface AudioClipKeyframesUpdate {
  type: "clip-keyframes";
  clipId: string;
  tracks: Record<string, unknown>;
}

export interface AudioClipPanUpdate {
  type: "clip-pan";
  clipId: string;
  pan: number;
}

export interface AudioClipRangeEffectsUpdate {
  type: "clip-range-effects";
  clipId: string;
  rangeEffects: Record<string, unknown>[];
}

export interface AudioTrackEffectParamUpdate {
  type: "track-effect-param";
  trackId: string;
  effectId: string;
  param: string;
  value: number;
}

export type AudioSyncUpdate =
  | AudioParamUpdate
  | AudioClipVolumeUpdate
  | AudioClipKeyframesUpdate
  | AudioClipPanUpdate
  | AudioClipRangeEffectsUpdate
  | AudioTrackEffectParamUpdate;

interface PendingEntry {
  seq: number;
  update: AudioSyncUpdate;
  sessionToken: string | null;
  projectGeneration: number;
}

interface InFlightEntry {
  seq: number;
  promise: Promise<void>;
}

export interface AudioParamSyncOptions {
  transport?: NativeAudioTransport;
  scheduleFrame?: (cb: () => void) => number;
  cancelFrame?: (id: number) => void;
  onSessionCurrent?: () => void;
  onFailure?: (error: unknown, key: string) => void;
}

import { defaultUnifiedParamScheduler } from "./command-mailbox";

function defaultSchedule(cb: () => void): number {
  return defaultUnifiedParamScheduler.schedule(cb);
}

function defaultCancel(id: number): void {
  defaultUnifiedParamScheduler.cancel(id);
}

export class AudioParamSyncController {
  private transport: NativeAudioTransport;
  private schedule: (cb: () => void) => number;
  private cancel: (id: number) => void;
  private onSessionCurrent: () => void;
  private onFailure: (error: unknown, key: string) => void;

  private seqCounter = 0;
  private contextEpoch = 0;
  private pending = new Map<string, PendingEntry>();
  private inFlight = new Map<string, InFlightEntry>();
  private latestSeqByKey = new Map<string, number>();
  private staleResponsesRejected = 0;
  private evictedPending = 0;
  private readonly maxPending = 256;
  private readonly maxConcurrent = 16;
  private frameId: number | null = null;

  constructor(options: AudioParamSyncOptions = {}) {
    this.transport = options.transport ?? nativeAudioTransport;
    this.schedule = options.scheduleFrame ?? defaultSchedule;
    this.cancel = options.cancelFrame ?? defaultCancel;
    this.onSessionCurrent = options.onSessionCurrent ?? markNativeAudioSessionCurrent;
    this.onFailure = options.onFailure ?? ((error, key) => {
      if (!isNativeShell() || String(error).includes("no-session")) return;
      markNativeAudioStale();
      toast.error("Audio update failed. Rebuilding the playback session.", {
        id: "native-audio-param-failure",
        description: `${key}: ${String(error)}`,
      });
    });
  }

  private getKey(update: AudioSyncUpdate): string {
    switch (update.type) {
      case "effect-param":
        return `param:${update.clipId}:${update.effectId}:${update.param}`;
      case "clip-volume":
        return `volume:${update.clipId}`;
      case "clip-pan":
        return `pan:${update.clipId}`;
      case "clip-keyframes":
        return `keyframes:${update.clipId}`;
      case "clip-range-effects":
        return `rangeEffects:${update.clipId}`;
      case "track-effect-param":
        return `param:track:${update.trackId}:${update.effectId}:${update.param}`;
    }
  }

  public queue(update: AudioSyncUpdate): void {
    const key = this.getKey(update);
    const seq = ++this.seqCounter;
    this.latestSeqByKey.set(key, seq);
    if (!this.pending.has(key) && this.pending.size >= this.maxPending) {
      let oldestKey: string | null = null;
      let oldestSeq = Number.POSITIVE_INFINITY;
      for (const [k, v] of this.pending.entries()) {
        if (v.seq < oldestSeq) {
          oldestSeq = v.seq;
          oldestKey = k;
        }
      }
      if (oldestKey !== null) {
        this.pending.delete(oldestKey);
        this.evictedPending += 1;
      }
    }
    this.pending.set(key, {
      seq, update, sessionToken: getAudioSessionToken(), projectGeneration: getProjectSwitchGeneration(),
    });
    this.scheduleDispatch();
  }

  private scheduleDispatch(): void {
    if (this.frameId !== null) return;
    this.frameId = this.schedule(() => {
      this.frameId = null;
      void this.dispatchBatch();
    });
  }

  private async dispatchBatch(): Promise<void> {
    if (this.pending.size === 0) return;

    const entriesToDispatch: Array<[string, PendingEntry]> = [];
    for (const [key, entry] of this.pending.entries()) {
      if (this.inFlight.size + entriesToDispatch.length >= this.maxConcurrent) {
        break;
      }
      if (!this.inFlight.has(key)) {
        entriesToDispatch.push([key, entry]);
      }
    }

    for (const [key, entry] of entriesToDispatch) {
      this.pending.delete(key);
      const seq = entry.seq;
      const epoch = this.contextEpoch;
      const current = () => epoch === this.contextEpoch && this.latestSeqByKey.get(key) === seq &&
        entry.projectGeneration === getProjectSwitchGeneration() && !isProjectSwitchInProgress() &&
        entry.sessionToken === getAudioSessionToken();

      const promise = this.executeUpdate(entry.update, entry.sessionToken)
        .then(() => {
          if (!current()) {
            this.staleResponsesRejected += 1;
            return;
          }
          this.onSessionCurrent();
        })
        .catch((err) => {
          if (!current()) {
            this.staleResponsesRejected += 1;
            return;
          }
          if (isNativeShell()) {
            pvLog(`audio-param-sync failed for ${key}: ${String(err)}`);
            this.onFailure(err, key);
          }
        })
        .finally(() => {
          if (this.inFlight.get(key)?.seq === seq) this.inFlight.delete(key);
          // If a newer update was queued while this one was in-flight, schedule another dispatch
          if (epoch === this.contextEpoch && (this.pending.has(key) || this.pending.size > 0)) {
            this.scheduleDispatch();
          }
        });

      this.inFlight.set(key, { seq, promise });
    }
  }

  private async executeUpdate(update: AudioSyncUpdate, sessionToken: string | null): Promise<unknown> {
    if (!sessionToken) throw new Error("AUDIO_SESSION_STALE_OR_UNAVAILABLE");
    switch (update.type) {
      case "effect-param":
        return this.transport.sessionSetEffectParam(
          update.clipId,
          update.effectId,
          update.param,
          update.value,
          sessionToken,
        );
      case "clip-volume":
        return this.transport.sessionSetClipVolume(
          update.clipId,
          update.volumePct,
          sessionToken,
        );
      case "clip-pan":
        return this.transport.sessionSetClipPan(
          update.clipId,
          update.pan,
          sessionToken,
        );
      case "clip-keyframes":
        return this.transport.sessionSetClipKeyframes(
          update.clipId,
          update.tracks,
          sessionToken,
        );
      case "clip-range-effects":
        return this.transport.sessionSetClipRangeEffects(
          update.clipId,
          update.rangeEffects,
          sessionToken,
        );
      case "track-effect-param":
        return this.transport.sessionSetTrackEffectParam(
          update.trackId,
          update.effectId,
          update.param,
          update.value,
          sessionToken,
        );
    }
  }

  public async flush(): Promise<void> {
    if (this.frameId !== null) {
      this.cancel(this.frameId);
      this.frameId = null;
    }
    await this.dispatchBatch();
    // Wait for all in-flight promises to complete
    while (this.inFlight.size > 0 || this.pending.size > 0) {
      const active = Array.from(this.inFlight.values()).map((e) => e.promise);
      await Promise.all(active);
      if (this.pending.size > 0) {
        await this.dispatchBatch();
      }
    }
  }

  public getPendingCount(): number {
    return this.pending.size;
  }

  public getInFlightCount(): number {
    return this.inFlight.size;
  }

  public getStaleResponsesRejected(): number {
    return this.staleResponsesRejected;
  }

  public getEvictedPendingCount(): number {
    return this.evictedPending;
  }

  public reset(): void {
    this.contextEpoch += 1;
    if (this.frameId !== null) {
      this.cancel(this.frameId);
      this.frameId = null;
    }
    this.pending.clear();
    this.inFlight.clear();
    this.latestSeqByKey.clear();
  }
}

// Global default singleton for production UI
export const defaultAudioParamSync = new AudioParamSyncController();

export function syncAudioEffectParam(
  clipId: string,
  effectId: string,
  param: string,
  value: number,
): void {
  defaultAudioParamSync.queue({
    type: "effect-param",
    clipId,
    effectId,
    param,
    value,
  });
}

export function syncAudioClipVolume(
  clipId: string,
  volumePct: number,
): void {
  defaultAudioParamSync.queue({
    type: "clip-volume",
    clipId,
    volumePct,
  });
}

export function syncAudioClipPan(
  clipId: string,
  pan: number,
): void {
  defaultAudioParamSync.queue({
    type: "clip-pan",
    clipId,
    pan,
  });
}

export function syncAudioClipKeyframes(
  clipId: string,
  tracks: Record<string, unknown>,
): void {
  defaultAudioParamSync.queue({
    type: "clip-keyframes",
    clipId,
    tracks,
  });
}

/**
 * Push the complete range-effects array of one clip to the native session.
 * Full replacement semantics (never merged); pass [] to clear. The session
 * validates and fails closed on unsupported kinds (never throws here).
 */
export function syncAudioClipRangeEffects(
  clipId: string,
  rangeEffects: Record<string, unknown>[],
): void {
  defaultAudioParamSync.queue({
    type: "clip-range-effects",
    clipId,
    rangeEffects,
  });
}

/**
 * Push ONE parameter of ONE effect on ONE track's insert chain to the
 * native session. Continuous params slew live through the session mailbox.
 */
export function syncTrackEffectParam(
  trackId: string,
  effectId: string,
  param: string,
  value: number,
): void {
  defaultAudioParamSync.queue({
    type: "track-effect-param",
    trackId,
    effectId,
    param,
    value,
  });
}

export function flushAudioParamSync(): Promise<void> {
  return defaultAudioParamSync.flush();
}
