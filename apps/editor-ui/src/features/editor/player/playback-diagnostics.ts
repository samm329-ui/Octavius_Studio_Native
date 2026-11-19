/**
 * player/playback-diagnostics.ts
 *
 * Presentation-based playback health. A frame rendered or queued is NOT a
 * presented frame: each lifecycle stage is counted separately so a frozen
 * monitor, a detached stream or a stale-generation frame can never be
 * reported as healthy.
 */

export type PlaybackHealth =
  | "idle"
  | "rendering"
  | "queued"
  | "published"
  | "live"
  | "paused-still"
  | "historical"
  | "frozen"
  | "detached"
  | "failed";

export interface PlaybackDiagnosticsSnapshot {
  health: PlaybackHealth;
  mode: "live" | "historical";
  renderRequested: number;
  renderCompleted: number;
  published: number;
  received: number;
  admitted: number;
  rejectedStale: number;
  uploaded: number;
  presented: number;
  dropped: number;
  detached: number;
  lastPresentedAt: number;
  detail: string | null;
}

const INITIAL: PlaybackDiagnosticsSnapshot = {
  health: "idle",
  mode: "live",
  renderRequested: 0,
  renderCompleted: 0,
  published: 0,
  received: 0,
  admitted: 0,
  rejectedStale: 0,
  uploaded: 0,
  presented: 0,
  dropped: 0,
  detached: 0,
  lastPresentedAt: 0,
  detail: null,
};

let snapshot: PlaybackDiagnosticsSnapshot = { ...INITIAL };
const listeners = new Set<() => void>();

function update(patch: Partial<PlaybackDiagnosticsSnapshot>): void {
  snapshot = { ...snapshot, ...patch };
  for (const listener of [...listeners]) {
    try { listener(); } catch { /* broken subscriber must not wedge diagnostics */ }
  }
}

export function subscribePlaybackDiagnostics(listener: () => void): () => void {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

export function getPlaybackDiagnostics(): PlaybackDiagnosticsSnapshot {
  return { ...snapshot };
}

export function noteRenderRequested(): void {
  if (snapshot.health === "idle" || snapshot.health === "frozen") {
    update({ health: "rendering" });
  }
}

export function noteRenderCompleted(): void {
  update({ renderCompleted: snapshot.renderCompleted + 1 });
}

export function notePublished(): void {
  update({ published: snapshot.published + 1, health: "queued" });
}

export function noteReceived(): void {
  update({ received: snapshot.received + 1 });
}

export function noteFrameAdmitted(): void {
  update({ admitted: snapshot.admitted + 1 });
}

export function noteFrameRejectedStale(): void {
  update({ rejectedStale: snapshot.rejectedStale + 1, dropped: snapshot.dropped + 1 });
}

export function noteUploaded(): void {
  update({ uploaded: snapshot.uploaded + 1 });
}

export function notePresented(): void {
  update({ presented: snapshot.presented + 1, lastPresentedAt: Date.now(), health: "live" });
}

export function notePausedStill(): void {
  update({ health: "paused-still" });
}

export function noteHistoricalMode(active: boolean): void {
  update({ mode: active ? "historical" : "live", health: active ? "historical" : "live" });
}

export function noteFrozen(): void {
  update({ health: "frozen" });
}

export function noteDetached(): void {
  update({ detached: snapshot.detached + 1, health: "detached" });
}

export function noteFailed(detail: string): void {
  update({ health: "failed", detail });
}
