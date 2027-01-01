/**
 * hooks/use-timeline-events.ts
 *
 * Bridge between the player-bus and the engine.
 *
 * Phase 3: there is no browser player element anymore. Player-bus
 * PLAY/PAUSE/TOGGLE_PLAY/SEEK events are routed to the engine store as
 * `setPlaying`/`setPlayhead` commands (via the ONE facade, so the native
 * store mirrors them) plus the native transport/audio drivers. The Rust
 * playback clock is the playhead authority; its ticks flow back through the
 * native transport mirror, so the timeline ruler follows playback with no
 * `frameupdate` listener and no player ref.
 */
import { useEffect, useRef } from "react";
import { engineStore } from "../engine/engine-core";
import { onPlayerEvent } from "./player-bus";
import { setPlayhead, setPlaying } from "../engine/commands";
import { pushLivePlayhead, flushLivePlayhead } from "../player/live-playhead";
import { driveNativeTransport, isNativeTransportDriving, isNativeTransportPlayPending } from "../player/native-transport-driver";
import { driveNativeAudio } from "../player/native-audio-driver";
import { createEditorDispatcher } from "../bridge/dispatch-facade";

// Lock 1: transport intents (setPlaying) go through the ONE facade so the
// native store learns transport state. Module-level: engineStore is the
// singleton, so one shared dispatcher is correct (no per-render binding).
// Local leg runs synchronously first (web timing unchanged); native leg is
// fire-and-forget with failures reported by the facade, never thrown here.
const dispatchIntent = createEditorDispatcher((command, opts) =>
  engineStore.applyPresentation(command),
);

const useTimelineEvents = (): void => {
  const fpsRef = useRef<number>(30);

  useEffect(() => {
    let prevIn: number | null | undefined = undefined;
    let prevOut: number | null | undefined = undefined;
    const syncMarks = (markIn: number | null, markOut: number | null) => {
      if (markIn === prevIn && markOut === prevOut) return;
      prevIn = markIn;
      prevOut = markOut;
      const inMs = markIn ?? 0;
      const outMs = markOut ?? 0;
      const enabled = markOut != null && outMs > inMs;
      void driveNativeTransport({
        type: "loop",
        enabled,
        inMs: enabled ? inMs : 0,
        outMs: enabled ? outMs : 0,
      });
    };
    const initialUi = engineStore.getState().ui;
    syncMarks(initialUi?.markIn ?? null, initialUi?.markOut ?? null);
    const unsub = engineStore.subscribe((state) => {
      const fps = state.sequences[state.rootSequenceId]?.fps ?? 30;
      fpsRef.current = fps;
      syncMarks(state.ui?.markIn ?? null, state.ui?.markOut ?? null);
    });
    return unsub;
  }, []);

  useEffect(() => {
    const unsub = onPlayerEvent((event) => {
      // W7.1: mirror every transport intent into the native engine. Phase 3:
      // there is no player element anymore — the native clock IS the
      // playhead authority (see native-transport-driver.ts) and the store
      // switch below lands the same intents locally. A no-op outside the
      // Tauri shell.
      // Phase 9: the native cpal sink rides the same intents (coverage is
      // disjoint by construction — blob rows lack native paths, native rows
      // lack playable URLs — so no mute arbitration; see
      // native-audio-driver.ts).
      switch (event.type) {
        case "SEEK":
          driveNativeTransport({ type: "seek", timeMs: event.timeMs });
          driveNativeAudio({ type: "seek", timeMs: event.timeMs });
          break;
        case "PLAY": {
          const ui = engineStore.getState().ui;
          const ph = ui?.playheadTime ?? 0;
          const inMs = ui?.markIn ?? null;
          const outMs = ui?.markOut ?? null;
          if (inMs != null && ph < inMs) {
            pushLivePlayhead(inMs, { force: true });
            void dispatchIntent(setPlayhead(inMs), { skipHistory: true });
            void driveNativeTransport({ type: "seek", timeMs: inMs });
            void driveNativeAudio({ type: "seek", timeMs: inMs });
          } else if (outMs != null && ph >= outMs) {
            const restartMs = inMs ?? 0;
            pushLivePlayhead(restartMs, { force: true });
            void dispatchIntent(setPlayhead(restartMs), { skipHistory: true });
            void driveNativeTransport({ type: "seek", timeMs: restartMs });
            void driveNativeAudio({ type: "seek", timeMs: restartMs });
          }
          driveNativeTransport({ type: "play" });
          driveNativeAudio({ type: "play" });
          break;
        }
        case "PAUSE":
          driveNativeTransport({ type: "pause" });
          driveNativeAudio({ type: "pause" });
          break;
        case "TOGGLE_PLAY": {
          const ui = engineStore.getState().ui;
          const willPause = Boolean(ui?.isPlaying || isNativeTransportPlayPending());
          if (!willPause) {
            const ph = ui?.playheadTime ?? 0;
            const inMs = ui?.markIn ?? null;
            const outMs = ui?.markOut ?? null;
            if (inMs != null && ph < inMs) {
              pushLivePlayhead(inMs, { force: true });
              void dispatchIntent(setPlayhead(inMs), { skipHistory: true });
              void driveNativeTransport({ type: "seek", timeMs: inMs });
              void driveNativeAudio({ type: "seek", timeMs: inMs });
            } else if (outMs != null && ph >= outMs) {
              const restartMs = inMs ?? 0;
              pushLivePlayhead(restartMs, { force: true });
              void dispatchIntent(setPlayhead(restartMs), { skipHistory: true });
              void driveNativeTransport({ type: "seek", timeMs: restartMs });
              void driveNativeAudio({ type: "seek", timeMs: restartMs });
            }
          }
          driveNativeTransport({
            type: "toggle",
            currentlyPlaying: ui?.isPlaying ?? false,
          });
          // PRA-06: the audio leg must follow the same pending-aware
          // decision as the transport leg (which converts toggle→pause
          // during preroll) — branching on store isPlaying alone started
          // audio while the transport correctly paused.
          driveNativeAudio(
            willPause
              ? { type: "pause" }
              : { type: "play" },
          );
          break;
        }
        case "SEEK_BY_FRAMES": {
          driveNativeTransport({ type: "stepFrames", frames: event.frames });
          // Both native legs belong in THIS switch — the switch above is the
          // native mirror, the switch below is the web player. The sink's target
          // is derived from the STORE playhead, exactly as the timeline header's
          // frame buttons derive theirs, and never from the web player's `ref`:
          // it used to live in the web switch behind `if (!ref) return`, so in
          // the shell the sink leg silently disappeared whenever no player
          // element was mounted, and its target came from a TypeScript-only
          // object rather than the playhead the user can see.
          const stepFps = fpsRef.current > 0 ? fpsRef.current : 30;
          const stepBaseMs = engineStore.getState().ui?.playheadTime ?? 0;
          driveNativeAudio({
            type: "seek",
            timeMs: Math.max(0, stepBaseMs + (event.frames / stepFps) * 1000),
          });
          break;
        }
      }
      if (isNativeTransportDriving()) return;
      switch (event.type) {
        case "SEEK": {
          pushLivePlayhead(event.timeMs, { force: true });
          void dispatchIntent(setPlaying(false), { skipHistory: true });
          break;
        }
        case "PLAY":
          void dispatchIntent(setPlaying(true), { skipHistory: true });
          break;
        case "PAUSE":
          void dispatchIntent(setPlaying(false), { skipHistory: true });
          // Land the exact final playhead in the store before isPlaying flips,
          // since readers switch to the store (not the live clock) once
          // paused — avoids up to one throttle-window of staleness at rest.
          flushLivePlayhead();
          break;
        case "TOGGLE_PLAY": {
          const current = engineStore.getState().ui?.isPlaying ?? false;
          void dispatchIntent(setPlaying(!current), { skipHistory: true });
          break;
        }
        case "SEEK_BY_FRAMES": {
          // Phase 3: step from the store playhead — the player element this
          // used to read is unmounted. The native clock leg above already
          // stepped Rust; this lands the same target in the store so paused
          // stepping responds immediately instead of waiting for ticks.
          const stepFps = fpsRef.current > 0 ? fpsRef.current : 30;
          const baseMs = engineStore.getState().ui?.playheadTime ?? 0;
          pushLivePlayhead(baseMs + (event.frames / stepFps) * 1000, { force: true });
          break;
        }
      }
    });
    return unsub;
  }, []);
};

export default useTimelineEvents;
