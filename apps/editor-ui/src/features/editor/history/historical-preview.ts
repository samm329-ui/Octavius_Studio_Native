/**
 * history/historical-preview.ts
 *
 * The VCS Preview boundary. The VCS supplies a read-only historical snapshot;
 * the isolated native context renders it. The live editor, undo history,
 * playback clock and audio session are never touched.
 */

import { nativeVcsClient, type HistoricalPreviewBinding } from "../bridge/native-vcs-client";
import { showEditorNotice } from "../editor-notice";
import { livePlayheadRef } from "../player/live-playhead";
import { nativeAudioTransport } from "../bridge/native-audio-transport";
import { engineStore } from "../engine/engine-core";
import { setPreviewModeActive } from "../preview-mode";
import { noteHistoricalMode } from "../player/playback-diagnostics";
import { selectDuration } from "../engine/selectors";
import {
  beginHistoricalTransport,
  endHistoricalTransport,
} from "../player/historical-transport";
import {
  exitHistoricalPreviewContext,
  setHistoricalPreviewContext,
} from "../player/preview-context";

export const HISTORICAL_PREVIEW_AVAILABLE = true;

export interface HistoricalPreviewDeps {
  previewVersion: (commitId: string) => Promise<Record<string, unknown> | null>;
  begin: (project: Record<string, unknown>, commitId: string) => Promise<HistoricalPreviewBinding | null>;
  frame: (timeMs: number, width: number, height: number) => Promise<unknown>;
  end: () => Promise<boolean>;
  notify: (message: string) => void;
  currentPlayheadMs: () => number;
  workingCommitId: () => string;
}

export interface HistoricalPreviewSessionView {
  commitId: string;
  workingCommitId: string;
  contextId: number;
}

export type HistoricalPreviewResult =
  | { kind: "unavailable" }
  | { kind: "previewing"; project: Record<string, unknown> };

const defaultDeps: HistoricalPreviewDeps = {
  previewVersion: (id) => nativeVcsClient.previewVersion(id),
  begin: (project, id) => nativeVcsClient.beginHistoricalPreview(project, id),
  frame: (timeMs, width, height) => nativeVcsClient.historicalPreviewFrame(timeMs, width, height),
  end: () => nativeVcsClient.endHistoricalPreview(),
  notify: showEditorNotice,
  currentPlayheadMs: () => livePlayheadRef.current,
  workingCommitId: () => "current",
};

let session: HistoricalPreviewSessionView | null = null;
let snapshot: HistoricalPreviewSessionView | null = null;
/** Live audio may have been playing at entry; restore only that exact state. */
let resumeLiveAudio = false;
const listeners = new Set<() => void>();

function publish(next: HistoricalPreviewSessionView | null): void {
  session = next;
  snapshot = next;
  setPreviewModeActive(next !== null);
  noteHistoricalMode(next !== null);
  for (const listener of [...listeners]) {
    try { listener(); } catch { /* a broken subscriber must not wedge preview */ }
  }
}

export function subscribeHistoricalPreview(listener: () => void): () => void {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

export function getHistoricalPreviewSnapshot(): HistoricalPreviewSessionView | null {
  return snapshot;
}

export function isHistoricalPreviewActive(): boolean {
  return session !== null;
}

/** Diagnostics/test hook: live subscribers must return to zero after exit. */
export function getHistoricalPreviewListenerCount(): number {
  return listeners.size;
}

export async function requestHistoricalPreview(
  commitId: string,
  overrides: Partial<HistoricalPreviewDeps> = {},
): Promise<HistoricalPreviewResult> {
  const deps: HistoricalPreviewDeps = { ...defaultDeps, ...overrides };
  if (!HISTORICAL_PREVIEW_AVAILABLE || !commitId) {
    deps.notify("Historical preview is not available.");
    return { kind: "unavailable" };
  }
  // VCS supplies the historical project as a pure read. It never hydrates
  // the live editor store, undo stack, clock or audio session.
  const project = await deps.previewVersion(commitId);
  if (!project) {
    deps.notify("Historical version could not be loaded.");
    return { kind: "unavailable" };
  }
  const binding = await deps.begin(project, commitId);
  if (!binding) {
    deps.notify("Historical preview context could not be created.");
    return { kind: "unavailable" };
  }
  // Freeze live audio before preview owns transport. The live clock is frozen
  // natively by the active historical session.
  resumeLiveAudio = engineStore.getState().ui?.isPlaying === true;
  await nativeAudioTransport.sessionPause();
  // The isolated context becomes the only authorized frame producer.
  setHistoricalPreviewContext(binding.context_id);
  publish({
    commitId,
    workingCommitId: deps.workingCommitId(),
    contextId: binding.context_id,
  });
  const duration = selectDuration(project as never);
  const fps = binding.timebase_num / Math.max(1, binding.timebase_den);
  beginHistoricalTransport(deps.currentPlayheadMs(), duration, fps, (timeMs) => {
    void deps.frame(timeMs, 0, 0);
  });
  await deps.frame(deps.currentPlayheadMs(), 0, 0);
  deps.notify(`Previewing version ${commitId.slice(0, 8)} — read-only.`);
  return { kind: "previewing", project };
}

export async function exitHistoricalPreview(
  overrides: Partial<HistoricalPreviewDeps> = {},
): Promise<void> {
  if (!isHistoricalPreviewActive()) return;
  const deps: HistoricalPreviewDeps = { ...defaultDeps, ...overrides };
  // End the native session first so an in-flight render cannot publish.
  await deps.end();
  endHistoricalTransport();
  // Restore the live attachment as the authorized presentation context.
  exitHistoricalPreviewContext();
  publish(null);
  // Restore live audio only if it was playing when preview began; the guard is
  // cleared now, so the normal audio driver path applies.
  if (resumeLiveAudio) {
    resumeLiveAudio = false;
    await nativeAudioTransport.sessionPlay();
  }
  deps.notify("Historical preview closed. Your working project is unchanged.");
}
