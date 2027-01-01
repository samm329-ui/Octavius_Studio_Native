import { tool, zodSchema } from "ai";
import { z } from "zod";
import { engineStore, getLinkedClipIds, type EditorCommand } from "@/features/editor/engine/engine-core";
import {
  deleteClip,
  moveClip,
  mergeClips,
  unmergeClip,
  setClipLabel,
  updateDetails,
  updateClipProperties,
  setSelection,
} from "@/features/editor/engine/commands";
import { resolveClipStrict, resolveTrackStrict, resolutionError } from "./resolve";
import { resolveClipSet } from "./semantic-resolve";
import { requiresApproval } from "./approval-policy";
import { dispatchEditorCommand, dispatchEditorCommands } from "@/features/editor/ai/runtime/scoped-dispatch";

function resolveClipRefs(ref?: string): { ids: string[]; error?: { ok: false; error: string; ambiguous?: any; notFound?: string[] } } {
  if (!ref) return { ids: [] };
  const single = resolveClipStrict(ref);
  if (single.status === "ambiguous") return { ids: [], error: resolutionError(single, "clips") as any };
  if (single.match) return { ids: [single.match.id] };
  const set = resolveClipSet(ref);
  if (set.status === "set" && set.clips.length) return { ids: set.clips.map((c) => c.id) };
  return { ids: [], error: { ok: false, error: `Clip(s) not found for "${ref}".` } };
}

export function buildClipOpsTools() {
  return {
    ripple_delete: tool({
      description:
        "Delete one or more clips (or collections) and ripple the timeline to close the gaps — canonical RIPPLE_DELETE. Supports multi-track, partial overlaps, linked A/V preservation, and empty-range gaps. Destructive.",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          clipIds: z.array(z.string()).optional(),
        }),
      ),
      needsApproval: requiresApproval("ripple_delete"),
      execute: async ({ clipId, clipIds }) => {
        const direct = (clipIds ?? []).filter(Boolean);
        let refs = direct;
        if (clipId) refs = [clipId];
        const all: string[] = [];
        for (const r of refs) {
          const res = resolveClipRefs(r);
          if (res.error) return res.error;
          all.push(...res.ids);
        }
        if (!all.length) return { ok: false, error: "No clips resolved." };

        const state = engineStore.getState();
        const regions = all
          .map((id) => state.clips[id])
          .filter(Boolean)
          .map((c) => ({ from: (c as { display: { from: number; to: number } }).display.from, to: (c as { display: { from: number; to: number } }).display.to }));
        if (regions.length === 0) return { ok: false, error: "No regions resolved." };

        // Use canonical RIPPLE_DELETE — single atomic operation, same as UI/context menu
        const { rippleDelete } = await import("@/features/editor/engine/commands");
        if (await dispatchEditorCommand(rippleDelete(regions, { mode: "all-unlocked" }, { preserveLinkedSync: true })) !== true)
          return { ok: false, error: "Native ripple delete was not confirmed." };
        return { ok: true, verified: true, deleted: all.length, regions };
      },
    }),

    merge_clips: tool({
      description:
        "Merge exactly two adjacent clips on the same track into one compound clip. Pass clipIds [A, B]; OR pass clipId with a single ref to merge that clip with its next neighbor on the same track; OR pass nothing to merge the first two clips of the current selection. Lossy (effects are flattened for video/audio). Destructive.",
      inputSchema: zodSchema(
        z.object({
          clipIds: z.array(z.string()).optional(),
          clipId: z.string().optional(),
        }),
      ),
      needsApproval: requiresApproval("merge_clips"),
      execute: async ({ clipIds, clipId }) => {
        const state = engineStore.getState();
        let pair: [string, string] | null = null;

        const resolveOne = (r: string): string | null =>
          state.clips[r] ? r : resolveClipStrict(r).match?.id ?? null;

        if (clipIds && clipIds.length === 2) {
          const [a, b] = clipIds.map(resolveOne);
          if (!a || !b) return { ok: false, error: "One of the clips was not found." };
          pair = [a, b];
        } else if (clipId) {
          // Merge the given clip with its NEXT neighbor on the same track.
          const a = resolveOne(clipId);
          if (!a) return { ok: false, error: "Clip not found." };
          const clipA = state.clips[a];
          const neighbor = Object.values(state.clips)
            .filter((c: any) => c.trackId === clipA.trackId && c.id !== a && c.display.from >= clipA.display.to)
            .sort((x: any, y: any) => x.display.from - y.display.from)[0];
          if (!neighbor) return { ok: false, error: "No clip follows this one on the same track — nothing to merge into." };
          pair = [a, (neighbor as any).id];
        } else {
          // Fall back to the selection (first two clips by timeline order).
          const sel = (state.ui?.selection ?? []) as string[];
          const ordered = sel
            .map((id) => state.clips[id])
            .filter(Boolean)
            .sort((x: any, y: any) => x.display.from - y.display.from);
          if (ordered.length >= 2) pair = [ordered[0].id, ordered[1].id];
        }

        if (!pair) return { ok: false, error: "Provide two adjacent clips (clipIds), one clip (clipId) to merge with its next neighbor, or select two clips." };
        // Validate like the manual context menu (timeline.tsx isMergeable):
        // exactly 2 clips, same track, same type, perfectly adjacent, and for
        // video/audio no effects on either side.
        const [aId, bId] = pair;
        const clipA = engineStore.getState().clips[aId];
        const clipB = engineStore.getState().clips[bId];
        if (!clipA || !clipB) return { ok: false, error: "Clips not found." };
        if (clipA.trackId !== clipB.trackId) {
          return { ok: false, error: "Clips must be on the same track to merge." };
        }
        if (clipA.type !== clipB.type) {
          return { ok: false, error: `Clips must be the same type (${clipA.type} vs ${clipB.type}).` };
        }
        const [first, second] = clipA.display.from <= clipB.display.from ? [clipA, clipB] : [clipB, clipA];
        if (first.display.to !== second.display.from) {
          return { ok: false, error: "Clips must be adjacent (no gap) to merge." };
        }
        if ((clipA.type === "video" || clipA.type === "audio") && (clipA.appliedEffects.length > 0 || clipB.appliedEffects.length > 0)) {
          return { ok: false, error: "Remove effects from both clips before merging (video/audio merges are lossless-only)." };
        }
        const applied = await dispatchEditorCommand(mergeClips([aId, bId] as [string, string]));
        return { ok: applied === true, verified: applied === true, merged: [aId, bId] };
      },
    }),

    unmerge_clip: tool({
      description: "Expand a merged (compound) clip back into its original child clips.",
      inputSchema: zodSchema(z.object({ clipId: z.string() })),
      needsApproval: requiresApproval("unmerge_clip"),
      execute: async ({ clipId }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const applied = await dispatchEditorCommand(unmergeClip(r.match.id));
        return { ok: applied === true, verified: applied === true, clipId: r.match.id };
      },
    }),

    toggle_clip_enabled: tool({
      description: "Enable or disable a clip (keep it on the timeline but skip it during playback).",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          enabled: z.boolean(),
        }),
      ),
      needsApproval: requiresApproval("toggle_clip_enabled"),
      execute: async ({ clipId, enabled }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        // Mirror the manual behavior: toggling a clip toggles its whole LINK
        // GROUP (e.g. extracted audio moves with its video). Toggling just
        // one side desyncs linked A/V during playback.
        const state = engineStore.getState();
        const clip = state.clips[r.match.id];
        const ids = clip.linkGroupId ? getLinkedClipIds(state, r.match.id) : [r.match.id];
        const toggleCmds: EditorCommand[] = ids.map(cid => updateDetails(cid, { enabled }));
        const applied = await dispatchEditorCommands(toggleCmds);
        return {
          ok: applied === true,
          verified: applied === true,
          clipId: r.match.id,
          enabled,
          affectedClips: ids,
        };
      },
    }),

    set_clip_label: tool({
      description: "Set a clip's label color (e.g. 'red', 'blue', 'green').",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          color: z.string().min(1),
        }),
      ),
      needsApproval: requiresApproval("set_clip_label"),
      execute: async ({ clipId, color }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const applied = await dispatchEditorCommand(setClipLabel(r.match.id, color));
        return { ok: applied === true, verified: applied === true, clipId: r.match.id, color };
      },
    }),

    rename_clip: tool({
      description: "Rename a clip on the timeline.",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          name: z.string().min(1),
        }),
      ),
      needsApproval: requiresApproval("rename_clip"),
      execute: async ({ clipId, name }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const applied = await dispatchEditorCommand(updateClipProperties(r.match.id, { name }));
        return { ok: applied === true, verified: applied === true, clipId: r.match.id, name };
      },
    }),

    select_all: tool({
      description: "Select every clip on the timeline.",
      inputSchema: zodSchema(z.object({})),
      needsApproval: requiresApproval("select_all"),
      execute: async () => {
        const ids = Object.keys(engineStore.getState().clips);
        void dispatchEditorCommand(setSelection(ids));
        return { ok: true, verified: (engineStore.getState().ui?.selection?.length ?? 0) === ids.length, selected: ids.length };
      },
    }),

    select_track: tool({
      description: "Select all clips on a track. Identify the track by id or name (e.g. 'V1').",
      inputSchema: zodSchema(z.object({ trackId: z.string().optional(), name: z.string().optional() })),
      needsApproval: requiresApproval("select_track"),
      execute: async ({ trackId, name }) => {
        const r = resolveTrackStrict(trackId ?? name);
        if (r.status === "ambiguous") return resolutionError(r, "tracks");
        if (!r.match) return { ok: false, error: "Track not found." };
        const ids = (engineStore.getState().tracks[r.match.id]?.clipIds as string[]) ?? [];
        void dispatchEditorCommand(setSelection(ids));
        return { ok: true, verified: (engineStore.getState().ui?.selection ?? []).length === ids.length, trackId: r.match.id, selected: ids.length };
      },
    }),
  };
}
