/**
 * player/historical-transport.ts
 *
 * Independent transport state for a historical VCS preview. While preview is
 * active, every play/seek/step/rate intent lands here — never on the live
 * playback clock, store playhead, or audio session.
 */

export interface HistoricalTransportState {
  sequence: number;
  playing: boolean;
  playhead_ms: number;
  playback_rate: number;
  loop_enabled: boolean;
  loop_in_ms: number;
  loop_out_ms: number;
}

export type HistoricalTransportIntent =
  | { type: "play" }
  | { type: "pause" }
  | { type: "stop" }
  | { type: "toggle"; currentlyPlaying: boolean }
  | { type: "seek"; timeMs: number }
  | { type: "stepFrames"; frames: number }
  | { type: "rate"; rate: number }
  | { type: "loop"; enabled: boolean; inMs: number; outMs: number };

let state: HistoricalTransportState | null = null;
let durationMs = 0;
let frameMs = 1000 / 30;
let frameCallback: ((timeMs: number) => void) | null = null;
let ticker: ReturnType<typeof setInterval> | null = null;
const listeners = new Set<() => void>();

function emit(): void {
  for (const listener of [...listeners]) {
    try { listener(); } catch { /* broken subscriber must not wedge transport */ }
  }
}

function stopTicker(): void {
  if (ticker !== null) {
    clearInterval(ticker);
    ticker = null;
  }
}

function startTicker(): void {
  stopTicker();
  ticker = setInterval(() => {
    if (!state || !state.playing) return;
    const next = state.playhead_ms + frameMs * state.playback_rate;
    state = { ...state, playhead_ms: next > durationMs ? 0 : next, sequence: state.sequence + 1 };
    emit();
    frameCallback?.(state.playhead_ms);
  }, Math.max(1, Math.round(frameMs)));
}

export function beginHistoricalTransport(
  initialMs: number,
  duration: number,
  fps: number,
  onFrame: (timeMs: number) => void,
): void {
  stopTicker();
  durationMs = Math.max(0, duration || 0);
  frameMs = 1000 / (fps > 0 ? fps : 30);
  frameCallback = onFrame;
  state = {
    sequence: 1,
    playing: false,
    playhead_ms: Math.max(0, initialMs),
    playback_rate: 1,
    loop_enabled: false,
    loop_in_ms: 0,
    loop_out_ms: durationMs,
  };
  emit();
}

export function endHistoricalTransport(): void {
  stopTicker();
  state = null;
  frameCallback = null;
  durationMs = 0;
  emit();
}

export function getHistoricalTransportSnapshot(): HistoricalTransportState | null {
  return state;
}

export function subscribeHistoricalTransport(listener: () => void): () => void {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

export function applyHistoricalTransportIntent(
  intent: HistoricalTransportIntent,
): HistoricalTransportState | null {
  if (!state) return null;
  const current = state;
  let playing = current.playing;
  let playhead = current.playhead_ms;
  let rate = current.playback_rate;
  let loopEnabled = current.loop_enabled;
  let loopIn = current.loop_in_ms;
  let loopOut = current.loop_out_ms;
  switch (intent.type) {
    case "play": playing = true; break;
    case "pause":
    case "stop": playing = false; break;
    case "toggle": playing = !intent.currentlyPlaying; break;
    case "seek": playhead = Math.max(0, Math.min(durationMs || Number.MAX_SAFE_INTEGER, intent.timeMs)); playing = false; break;
    case "stepFrames":
      playhead = Math.max(0, Math.min(durationMs || Number.MAX_SAFE_INTEGER, playhead + intent.frames * frameMs));
      playing = false;
      break;
    case "rate": rate = Math.max(0.1, Math.min(4, intent.rate)); break;
    case "loop": loopEnabled = intent.enabled; loopIn = intent.inMs; loopOut = intent.outMs; break;
  }
  state = {
    sequence: current.sequence + 1,
    playing,
    playhead_ms: playhead,
    playback_rate: rate,
    loop_enabled: loopEnabled,
    loop_in_ms: loopIn,
    loop_out_ms: loopOut,
  };
  if (playing) startTicker(); else stopTicker();
  emit();
  frameCallback?.(state.playhead_ms);
  return state;
}
