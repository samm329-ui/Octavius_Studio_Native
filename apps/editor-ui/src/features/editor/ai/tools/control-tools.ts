import { tool, zodSchema } from "ai";
import { z } from "zod";
import {
  engineStore,
  setSelection,
  setPlayhead,
} from "@/features/editor/engine";
import {
  setPlaying,
  setMarkIn,
  setMarkOut,
  clearMarks,
  updateTrack,
  linkClips,
  unlinkClips,
} from "@/features/editor/engine/commands";
import { resolveClipStrict, resolveTrackStrict, resolutionError } from "./resolve";
import { requiresApproval } from "./approval-policy";
import {
  driveNativeTransport,
} from "@/features/editor/player/native-transport-driver";
import { driveNativeAudio } from "@/features/editor/player/native-audio-driver";
import { dispatchEditorCommand } from "@/features/editor/ai/runtime/scoped-dispatch";
import { performUndo, performRedo } from "@/features/editor/bridge/native-history-actions";

/** Read the project fps so frame-stepping converts ms -> frame durations. */
function projectFps(): number {
  const s = engineStore.getState() as any;
  const seq = s.sequences?.[s.rootSequenceId];
  return seq?.fps ?? 30;
}

export function buildControlTools() {
  return {
    select_clip: tool({
      description:
        "Select a clip on the timeline (so subsequent edits target it). Identify by clipId or a natural-language reference (e.g. 'last clip', 'selected clip', 'the clip on V1'). Pass no clipId to clear the selection.",
      inputSchema: zodSchema(z.object({ clipId: z.string().optional() })),
      needsApproval: requiresApproval("select_clip"),
      execute: async ({ clipId }) => {
        if (!clipId) {
          void dispatchEditorCommand(setSelection([]));
          return { ok: true, verified: (engineStore.getState().ui?.selection?.length ?? 0) === 0, selection: [] };
        }
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        void dispatchEditorCommand(setSelection([r.match.id]));
        return {
          ok: true,
          verified: engineStore.getState().ui?.selection?.[0] === r.match.id,
          selection: [r.match.id],
        };
      },
    }),

    set_playhead: tool({
      description: "Move the playhead (current time indicator) to a timeline position in milliseconds. Also seeks the native preview transport so the monitor matches.",
      inputSchema: zodSchema(z.object({ timeMs: z.number() })),
      needsApproval: requiresApproval("set_playhead"),
      execute: async ({ timeMs }) => {
        void dispatchEditorCommand(setPlayhead(timeMs));
        await driveNativeTransport({ type: "seek", timeMs });
        driveNativeAudio({ type: "seek", timeMs });
        return { ok: true, verified: engineStore.getState().ui?.playheadTime === timeMs, playheadMs: timeMs };
      },
    }),

    undo: tool({
      description: "Undo the last editor action.",
      inputSchema: zodSchema(z.object({})),
      needsApproval: requiresApproval("undo"),
      execute: async () => {
        // The shared history action rather than the engine store's own undo:
        // inside the shell Rust owns history and the local stack holds no
        // entries, so undoing only the local mirror reported success while the
        // project — and the exported result — stayed changed.
        const applied = await performUndo();
        if (!applied) {
          return {
            ok: false,
            verified: false,
            error:
              "Nothing to undo (history is empty, undo is disabled in historical preview, or the native undo failed).",
          };
        }
        return { ok: true };
      },
    }),

    redo: tool({
      description: "Redo the last undone editor action.",
      inputSchema: zodSchema(z.object({})),
      needsApproval: requiresApproval("redo"),
      execute: async () => {
        const applied = await performRedo();
        if (!applied) {
          return {
            ok: false,
            verified: false,
            error:
              "Nothing to redo (redo history is empty, redo is disabled in historical preview, or the native redo failed).",
          };
        }
        return { ok: true };
      },
    }),

    play: tool({
      description: "Start timeline playback from the current playhead.",
      inputSchema: zodSchema(z.object({})),
      needsApproval: requiresApproval("play"),
      execute: async () => {
        void dispatchEditorCommand(setPlaying(true));
        // The native clock is the playhead authority, so a store-only dispatch
        // flipped the icon while nothing actually played. Drive both legs and
        // verify against the NATIVE transport, not the store we just wrote.
        const [transport] = await Promise.all([
          driveNativeTransport({ type: "play" }),
          Promise.resolve(driveNativeAudio({ type: "play" })),
        ]);
        const nativePlaying = transport?.playing ?? null;
        return {
          ok: true,
          verified: nativePlaying ?? engineStore.getState().ui?.isPlaying === true,
          playing: true,
          via: nativePlaying === null ? "web" : "native",
        };
      },
    }),

    pause: tool({
      description: "Pause timeline playback (leaves the playhead where it is).",
      inputSchema: zodSchema(z.object({})),
      needsApproval: requiresApproval("pause"),
      execute: async () => {
        void dispatchEditorCommand(setPlaying(false));
        const [transport] = await Promise.all([
          driveNativeTransport({ type: "pause" }),
          Promise.resolve(driveNativeAudio({ type: "pause" })),
        ]);
        const nativePlaying = transport?.playing ?? null;
        return {
          ok: true,
          verified: nativePlaying === null
            ? engineStore.getState().ui?.isPlaying === false
            : nativePlaying === false,
          playing: false,
          via: nativePlaying === null ? "web" : "native",
        };
      },
    }),

    stop: tool({
      description: "Stop playback and return the playhead to the start of the timeline.",
      inputSchema: zodSchema(z.object({})),
      needsApproval: requiresApproval("stop"),
      execute: async () => {
        void dispatchEditorCommand(setPlaying(false));
        void dispatchEditorCommand(setPlayhead(0));
        await driveNativeTransport({ type: "pause" });
        await driveNativeTransport({ type: "seek", timeMs: 0 });
        driveNativeAudio({ type: "pause" });
        driveNativeAudio({ type: "seek", timeMs: 0 });
        return { ok: true, verified: engineStore.getState().ui?.playheadTime === 0 && engineStore.getState().ui?.isPlaying === false, playing: false, playheadMs: 0 };
      },
    }),

    loop: tool({
      description: "Set the loop/work-area region (mark in and mark out) in milliseconds so playback loops between them. Pass markInMs/markOutMs, or null for BOTH to clear the work area.",
      inputSchema: zodSchema(
        z.object({
          markInMs: z.number().nullable().optional(),
          markOutMs: z.number().nullable().optional(),
        }),
      ),
      needsApproval: requiresApproval("loop"),
      execute: async ({ markInMs, markOutMs }) => {
        // Explicit null on BOTH clears the work area; individual nulls leave the other side alone.
        if (markInMs === null && markOutMs === null) {
          void dispatchEditorCommand(clearMarks());
          // The native clock owns looping; a store-only clear never reached it.
          await driveNativeTransport({ type: "loop", enabled: false, inMs: 0, outMs: 0 });
          const ui = engineStore.getState().ui;
          return { ok: true, verified: ui?.markIn == null && ui?.markOut == null, markInMs: null, markOutMs: null, cleared: true };
        }
        if (markInMs != null) void dispatchEditorCommand(setMarkIn(markInMs));
        if (markOutMs != null) void dispatchEditorCommand(setMarkOut(markOutMs));
        const ui = engineStore.getState().ui;
        const inMs = ui?.markIn ?? 0;
        const outMs = ui?.markOut ?? 0;
        // Only meaningful with both ends set; a half-open area is a no-op that
        // would otherwise enable an "always loops" state in the native clock.
        const enabled = inMs > 0 && outMs > inMs;
        await driveNativeTransport({ type: "loop", enabled, inMs, outMs });
        return { ok: true, verified: true, markInMs: inMs, markOutMs: outMs, loopEnabled: enabled };
      },
    }),

    step_frame: tool({
      description: "Step the playhead by one or more frames. direction +1 = forward, -1 = backward; frames defaults to 1.",
      inputSchema: zodSchema(
        z.object({
          direction: z.number().int(),
          frames: z.number().int().positive().optional(),
        }),
      ),
      needsApproval: requiresApproval("step_frame"),
      execute: async ({ direction, frames = 1 }) => {
        const fps = projectFps();
        const frameMs = 1000 / fps;
        const cur = engineStore.getState().ui?.playheadTime ?? 0;
        const next = Math.max(0, cur + direction * frames * frameMs);
        void dispatchEditorCommand(setPlayhead(next));
        await driveNativeTransport({ type: "seek", timeMs: next });
        driveNativeAudio({ type: "seek", timeMs: next });
        return { ok: true, verified: engineStore.getState().ui?.playheadTime === next, playheadMs: next };
      },
    }),

    update_track: tool({
      description:
        "Change a track's state: mute, lock, hide, or rename it. Identify the track by id or name (e.g. 'V1', 'A1').",
      inputSchema: zodSchema(
        z.object({
          trackId: z.string().optional(),
          name: z.string().optional(),
          muted: z.boolean().optional(),
          locked: z.boolean().optional(),
          hidden: z.boolean().optional(),
        }),
      ),
      needsApproval: requiresApproval("update_track"),
      execute: async ({ trackId, name, muted, locked, hidden }) => {
        const r = resolveTrackStrict(trackId ?? name);
        if (r.status === "ambiguous") return resolutionError(r, "tracks");
        if (!r.match) return { ok: false, error: "Track not found." };
        const patch: Record<string, unknown> = {};
        if (muted !== undefined) patch.muted = muted;
        if (locked !== undefined) patch.locked = locked;
        if (hidden !== undefined) patch.hidden = hidden;
        if (name !== undefined) patch.name = name;
        if (await dispatchEditorCommand(updateTrack(r.match.id, patch)) !== true)
          return { ok: false, error: "Native track update was not confirmed." };
        return { ok: true, verified: true, trackId: r.match.id, patch };
      },
    }),

    link_clips: tool({
      description: "Link two or more clips so they move and stay in sync together (e.g. link extracted audio to its video).",
      inputSchema: zodSchema(z.object({ clipIds: z.array(z.string()).min(2) })),
      needsApproval: requiresApproval("link_clips"),
      execute: async ({ clipIds }) => {
        const resolved = clipIds.map((id) => resolveClipStrict(id));
        const bad = resolved.find((r) => !r.match);
        if (bad) return { ok: false, error: "One of the clips was not found." };
        const ids = resolved.map((r) => r.match!.id);
        if (await dispatchEditorCommand(linkClips(ids)) !== true)
          return { ok: false, error: "Native clip linking was not confirmed." };
        return { ok: true, verified: true, linked: ids };
      },
    }),

    unlink_clips: tool({
      description: "Remove the link between clips so they can be moved independently.",
      inputSchema: zodSchema(z.object({ clipIds: z.array(z.string()).min(2) })),
      needsApproval: requiresApproval("unlink_clips"),
      execute: async ({ clipIds }) => {
        const resolved = clipIds.map((id) => resolveClipStrict(id));
        const bad = resolved.find((r) => !r.match);
        if (bad) return { ok: false, error: "One of the clips was not found." };
        const ids = resolved.map((r) => r.match!.id);
        if (await dispatchEditorCommand(unlinkClips(ids)) !== true)
          return { ok: false, error: "Native clip unlinking was not confirmed." };
        return { ok: true, verified: true, unlinked: ids };
      },
    }),
  };
}
