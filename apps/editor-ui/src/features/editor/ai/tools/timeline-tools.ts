import { tool, zodSchema } from "ai";
import { z } from "zod";
import { engineStore, trimClip, splitClip, moveClip, deleteClip, deleteClips } from "@/features/editor/engine";
import { getLinkedClipIds } from "@/features/editor/engine/engine-core";
import { cloneClip } from "@/features/editor/engine/commands";
import { addFileToTimeline, addVideoWithAudioExtraction } from "@/store/upload-store";
import { resolveClipStrict, resolveMediaStrict, resolutionError } from "./resolve";
import { resolveClipSet } from "./semantic-resolve";
import { requiresApproval } from "./approval-policy";
import { dispatchEditorCommand, dispatchEditorCommands, dispatchAndReadNativeProject } from "@/features/editor/ai/runtime/scoped-dispatch";

export function buildTimelineTools() {
  return {
    add_to_timeline: tool({
      description:
        "Add a media asset to the timeline (as a new clip). Identify the asset by fileName or fileId. Optionally specify a target track id and a start position in milliseconds.",
      inputSchema: zodSchema(
        z.object({
          fileName: z.string().optional(),
          fileId: z.string().optional(),
          trackId: z.string().optional(),
          positionMs: z.number().optional(),
        }),
      ),
      execute: async ({ fileName, fileId, trackId, positionMs }) => {
        // Project-media resolution: uploads first, library rows bridged second.
        const upload = resolveMediaStrict(fileId ?? fileName);
        if (upload.match) {
          const u = upload.match;
          let res: { success: boolean; error: string | null; clipId?: string | null; nativeCommitted?: boolean };
          let audioClipId: string | null | undefined;
          if (u.type === "video") {
            const v = await addVideoWithAudioExtraction(u, trackId, positionMs, undefined, "gapFit", undefined, true);
            res = { success: v.success, error: v.error, clipId: v.videoClipId ?? null, nativeCommitted: v.nativeCommitted };
            audioClipId = v.audioClipId ?? null;
          } else {
            res = await addFileToTimeline(u, trackId, positionMs, undefined, "gapFit", true);
          }
          if (!res.success) return { ok: false, error: res.error, committed: res.nativeCommitted, clipId: res.clipId };
          return { ok: true, clipId: res.clipId, audioClipId, asset: u.fileName };
        }
        const uploadRes = upload.status === "ambiguous"
          ? resolutionError(upload, "media assets")
          : { ok: false as const, error: "Media asset not found." };
        return uploadRes;
      },
    }),

    trim_clip: tool({
      description:
        "Trim a clip on the timeline. Set its visible span with startMs/endMs (timeline milliseconds). Optionally set source in/out with trimStartMs/trimEndMs. Identify the clip by clipId or use the selected clip. Linked companion clips (e.g. extracted audio) are trimmed in sync automatically.",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          startMs: z.number(),
          endMs: z.number(),
          trimStartMs: z.number().optional(),
          trimEndMs: z.number().optional(),
          syncLinked: z.boolean().default(true),
        }),
      ),
      needsApproval: requiresApproval("trim_clip"),
      execute: async ({ clipId, startMs, endMs, trimStartMs, trimEndMs, syncLinked }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const clip = r.match;
        const display = { from: startMs, to: endMs };
        const trim =
          trimStartMs != null && trimEndMs != null
            ? { from: trimStartMs, to: trimEndMs }
            : undefined;
        const commands = [trimClip(clip.id, display, trim)];

        // Linked A/V sync — mirrors the manual trim engine (trimClipEdge
        // syncs linked companions; the absolute TRIM_CLIP path does not).
        // Apply the same timeline delta to each linked companion so the
        // audio stays aligned with the video.
        const synced: string[] = [];
        if (syncLinked) {
          const deltaFrom = startMs - clip.display.from;
          const deltaDur = endMs - startMs - (clip.display.to - clip.display.from);
          if (deltaFrom !== 0 || deltaDur !== 0) {
            const linked = getLinkedClipIds(engineStore.getState(), clip.id).filter((cid: string) => cid !== clip.id);
            for (const cid of linked) {
              const c = engineStore.getState().clips[cid];
              if (!c) continue;
              const newFrom = Math.max(0, c.display.from + deltaFrom);
              const newTo = Math.max(newFrom + 1, c.display.to + deltaFrom + deltaDur);
              commands.push(trimClip(cid, { from: newFrom, to: newTo }));
              synced.push(cid);
            }
          }
        }

        const applied = await dispatchEditorCommands(commands);
        return {
          ok: applied === true,
          verified: applied === true,
          clipId: clip.id,
          display: applied ? display : undefined,
          syncedLinkedClips: applied ? synced : [],
        };
      },
    }),

    split_clip: tool({
      description: "Split a clip at a given timeline position in milliseconds. Identify by clipId or use the selected clip.",
      inputSchema: zodSchema(
        z.object({ clipId: z.string().optional(), atMs: z.number() }),
      ),
      needsApproval: requiresApproval("split_clip"),
      execute: async ({ clipId, atMs }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        // Strict interior only: at an edge the native reducer declines and the
        // tool must report that honestly instead of claiming a split happened.
        if (atMs <= r.match.display.from || atMs >= r.match.display.to) {
          return { ok: false, error: "Split point must be strictly inside the clip." };
        }
        const applied = await dispatchEditorCommand(splitClip(r.match.id, atMs));
        return { ok: applied === true, clipId: r.match.id, atMs };
      },
    }),

    move_clip: tool({
      description: "Move a clip to a new timeline position (and optionally a different track). Identify by clipId or use the selected clip.",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          toMs: z.number(),
          trackId: z.string().optional(),
        }),
      ),
      needsApproval: requiresApproval("move_clip"),
      execute: async ({ clipId, toMs, trackId }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const applied = await dispatchEditorCommand(moveClip(r.match.id, toMs, trackId));
        return {
          ok: applied === true,
          verified: applied === true,
          clipId: r.match.id,
          toMs,
          trackId: trackId ?? r.match.trackId,
        };
      },
    }),

    delete_clip: tool({
      description:
        "Delete a clip (or a set of clips) from the timeline. Identify by clipId, a natural-language reference (e.g. 'last clip', 'selected clip', 'the clip under the playhead', 'the clip on V1', 'the clip after interview'), or a collection (e.g. 'all clips after the playhead', 'all clips on V1'). This is destructive.",
      inputSchema: zodSchema(z.object({ clipId: z.string().optional() })),
      needsApproval: requiresApproval("delete_clip"),
      execute: async ({ clipId }) => {
        const ref = clipId ?? "";
        const setRes = resolveClipSet(ref);
        if (setRes.status === "set" && setRes.clips.length > 0) {
          const ids = setRes.clips.map((c) => c.id);
          const applied = await dispatchEditorCommand(deleteClips(ids));
          return {
            ok: applied === true,
            verified: applied === true,
            deletedCount: applied ? ids.length : 0,
            label: setRes.label,
          };
        }
        const r = resolveClipStrict(ref);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const id = r.match.id;
        const applied = await dispatchEditorCommand(deleteClip(id));
        return { ok: applied === true, verified: applied === true, deletedClipId: id };
      },
    }),

    duplicate_clip: tool({
      description:
        "Duplicate (clone) a clip onto a new lane so the copy can be edited independently. Identify by clipId or a natural-language reference (e.g. 'last clip', 'selected clip').",
      inputSchema: zodSchema(z.object({ clipId: z.string().optional() })),
      needsApproval: requiresApproval("duplicate_clip"),
      execute: async ({ clipId }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const before = new Set(Object.keys(engineStore.getState().clips));
        const project = await dispatchAndReadNativeProject(cloneClip(r.match.id));
        const afterClips = project?.clips ?? {};
        const selectedId = project?.ui?.selection?.[0];
        const newId = selectedId && !before.has(selectedId) && afterClips[selectedId] ? selectedId : null;
        const created = newId ? afterClips[newId] : null;
        return { ok: project != null && created != null, verified: created != null, sourceClipId: r.match.id, newClipId: newId };
      },
    }),
  };
}
