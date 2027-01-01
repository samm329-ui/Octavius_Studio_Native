import { tool, zodSchema } from "ai";
import { z } from "zod";
import { engineStore, addMarker, updateMarker, removeMarker, clearMarkers, nanoid } from "@/features/editor/engine";
import { seekToTimeMs } from "@/features/editor/player/native-seek";
import { selectTimelineMarkers } from "@/features/editor/engine/selectors";
import type { MarkerColor } from "@/features/editor/engine";
import { requiresApproval } from "./approval-policy";
import { dispatchEditorCommand } from "@/features/editor/ai/runtime/scoped-dispatch";

const MARKER_COLORS: MarkerColor[] = ["color1", "color2", "color3", "color4", "color5", "color6", "color7", "color8", "color9", "color10"];

export function buildMarkerTools() {
  return {
    add_marker: tool({
      description:
        "Add a timeline marker at a given time (ms). Optional label and a color index 1-10. Markers are lightweight navigation aids and don't change media.",
      inputSchema: zodSchema(
        z.object({
          timeMs: z.number(),
          label: z.string().optional(),
          colorIndex: z.number().min(1).max(10).optional(),
          clipId: z.string().optional(),
        }),
      ),
      needsApproval: requiresApproval("add_marker"),
      execute: async ({ timeMs, label, colorIndex, clipId }) => {
        const id = nanoid();
        const color: MarkerColor = MARKER_COLORS[(colorIndex ?? 1) - 1] ?? "color1";
        const applied = await dispatchEditorCommand(
          addMarker({
            id,
            timeMs,
            label: label ?? "",
            color,
            type: clipId ? "clip" : "sequence",
            clipId,
          }),
        );
        return { ok: applied === true, verified: applied === true, markerId: id, timeMs, label: label ?? "" };
      },
    }),

    remove_marker: tool({
      description: "Remove a timeline marker by its id (use list_markers to find ids).",
      inputSchema: zodSchema(z.object({ markerId: z.string() })),
      needsApproval: requiresApproval("remove_marker"),
      execute: async ({ markerId }) => {
        const applied = await dispatchEditorCommand(removeMarker(markerId));
        return { ok: applied === true, verified: applied === true, markerId };
      },
    }),

    list_markers: tool({
      description: "List all timeline markers with their time, label and color.",
      inputSchema: zodSchema(z.object({})),
      needsApproval: requiresApproval("list_markers"),
      execute: async () => {
        const markers = selectTimelineMarkers(engineStore.getState()).map((m) => ({
          id: m.id,
          timeMs: m.timeMs,
          label: m.label,
          color: m.color,
          clipId: m.clipId ?? null,
        }));
        return { ok: true, count: markers.length, markers };
      },
    }),

    update_marker: tool({
      description: "Update a marker's time, label or color. Identify by markerId (use list_markers to find ids).",
      inputSchema: zodSchema(
        z.object({
          markerId: z.string(),
          timeMs: z.number().optional(),
          label: z.string().optional(),
          colorIndex: z.number().min(1).max(10).optional(),
        }),
      ),
      needsApproval: requiresApproval("update_marker"),
      execute: async ({ markerId, timeMs, label, colorIndex }) => {
        const updates: Record<string, unknown> = {};
        if (timeMs !== undefined) updates.timeMs = timeMs;
        if (label !== undefined) updates.label = label;
        if (colorIndex !== undefined) updates.color = MARKER_COLORS[colorIndex - 1] ?? "color1";
        const applied = await dispatchEditorCommand(updateMarker(markerId, updates as never));
        return {
          ok: applied === true,
          verified: applied === true,
          markerId,
          updates: applied ? updates : null,
        };
      },
    }),

    goto_next_marker: tool({
      description: "Move the playhead to the next marker after the current playhead position.",
      inputSchema: zodSchema(z.object({})),
      needsApproval: requiresApproval("goto_next_marker"),
      execute: async () => {
        const state = engineStore.getState();
        const ph = state.ui?.playheadTime ?? 0;
        const next = selectTimelineMarkers(state)
          .filter((m) => m.timeMs > ph)
          .sort((a, b) => a.timeMs - b.timeMs)[0];
        if (!next) return { ok: false, error: "No marker after the playhead." };
        seekToTimeMs((cmd) => { void dispatchEditorCommand(cmd); }, next.timeMs);
        return { ok: true, verified: engineStore.getState().ui?.playheadTime === next.timeMs, markerId: next.id, timeMs: next.timeMs, label: next.label };
      },
    }),

    goto_previous_marker: tool({
      description: "Move the playhead to the previous marker before the current playhead position.",
      inputSchema: zodSchema(z.object({})),
      needsApproval: requiresApproval("goto_previous_marker"),
      execute: async () => {
        const state = engineStore.getState();
        const ph = state.ui?.playheadTime ?? 0;
        const prev = selectTimelineMarkers(state)
          .filter((m) => m.timeMs < ph)
          .sort((a, b) => b.timeMs - a.timeMs)[0];
        if (!prev) return { ok: false, error: "No marker before the playhead." };
        seekToTimeMs((cmd) => { void dispatchEditorCommand(cmd); }, prev.timeMs);
        return { ok: true, verified: engineStore.getState().ui?.playheadTime === prev.timeMs, markerId: prev.id, timeMs: prev.timeMs, label: prev.label };
      },
    }),

    clear_markers: tool({
      description: "Remove all timeline markers. Use this when the user wants to clear navigation markers.",
      inputSchema: zodSchema(z.object({})),
      needsApproval: requiresApproval("clear_markers"),
      execute: async () => {
        const before = selectTimelineMarkers(engineStore.getState()).length;
        const applied = await dispatchEditorCommand(clearMarkers());
        return { ok: applied === true, verified: applied === true, removed: applied ? before : 0 };
      },
    }),
  };
}
