import { tool, zodSchema } from "ai";
import { z } from "zod";
import { engineStore, addTrack, createTrack, removeTrack, updateTrack, getTrackGroup, type EditorCommand } from "@/features/editor/engine";
import { resolveTrackStrict, resolutionError } from "./resolve";
import { requiresApproval } from "./approval-policy";
import { dispatchEditorCommand, dispatchEditorCommands } from "@/features/editor/ai/runtime/scoped-dispatch";

const TYPE_TO_PREFIX: Record<string, string> = {
  video: "V",
  audio: "A",
  text: "T",
  caption: "S",
  overlay: "O",
};

const TYPE_TO_GROUP: Record<string, string> = {
  video: "video",
  overlay: "video",
  text: "text",
  caption: "subtitle",
  audio: "audio",
};

function resolveTrackRef(ref?: string) {
  const r = resolveTrackStrict(ref);
  if (r.status === "ambiguous") return resolutionError(r, "tracks");
  if (!r.match) return { ok: false, error: "Track not found." } as const;
  return { ok: true as const, id: r.match.id };
}

/**
 * SINGLE naming/order authority for agent track creation.
 *
 * Computes the next free track number + order inside a track GROUP:
 * - next number = max numeric suffix in the group's names + 1 (with a
 *   uniqueness guard so custom-named tracks can never collide)
 * - order = max order within the group + 1 (track ordering is per-group;
 *   see selectOrderedTracks which sorts by group first, then order)
 *
 * NOTE: order is scoped to the group on purpose — V and A tracks each have
 * their own 0..n sequence (upload-store's ensurePairedAudioTrack uses the
 * same convention).
 */
export function nextTrackNameAndOrder(type: string): { name: string; order: number } {
  const group = TYPE_TO_GROUP[type];
  if (!group) {
    throw new Error(`Unknown track type "${type}". Use one of: video, audio, caption, text, overlay.`);
  }
  const prefix = TYPE_TO_PREFIX[type] ?? "V";
  const tracks = Object.values(engineStore.getState().tracks) as any[];
  const groupTracks = tracks.filter((t) => getTrackGroup(t) === group);

  let maxNum = 0;
  let maxOrder = -1;
  for (const t of groupTracks) {
    const m = String(t.name ?? "").match(/(\d+)\s*$/);
    const n = m ? parseInt(m[1], 10) : NaN;
    if (!Number.isNaN(n)) maxNum = Math.max(maxNum, n);
    if (typeof t.order === "number") maxOrder = Math.max(maxOrder, t.order);
  }

  const order = maxOrder >= 0 ? maxOrder + 1 : groupTracks.length;

  // Uniqueness guard: walk forward until the name is free. Custom-named
  // tracks (e.g. "Interviews") don't feed maxNum, so without this a group
  // whose tracks were all renamed could mint a duplicate "V1".
  let candidateNum = maxNum + 1;
  const takenNames = new Set(groupTracks.map((t) => String(t.name ?? "")));
  while (takenNames.has(`${prefix}${candidateNum}`)) candidateNum++;
  return { name: `${prefix}${candidateNum}`, order };
}

/** Rebuild contiguous per-group names/orders, PRESERVING custom names. */
function renumberCommands(lanes: any[]): EditorCommand[] {
  const prefix = lanes[0] ? TYPE_TO_PREFIX[lanes[0].type] ?? "V" : "V";
  let autoNum = 1;
  const renumberCmds: EditorCommand[] = [];
  lanes.forEach((t, i) => {
    const isAutoNamed = new RegExp(`^${TYPE_TO_PREFIX[t.type] ?? prefix}\\d+$`).test(String(t.name ?? ""));
    const patch: { order: number; name?: string } = { order: i };
    if (isAutoNamed) patch.name = `${TYPE_TO_PREFIX[t.type] ?? prefix}${autoNum++}`;
    renumberCmds.push(updateTrack(t.id, patch));
  });
  return renumberCmds;
}

export function buildTrackTools() {
  return {
    add_track: tool({
      description:
        "Add a new empty track to the timeline. type MUST match the user's words: video track -> 'video', audio track -> 'audio'; only use 'text'/'caption' when explicitly requested; overlay for picture-in-picture. Automatically names it V2/A2 etc. and appends at the end of its group.",
      inputSchema: zodSchema(
        z.object({
          type: z.enum(["video", "audio", "caption", "text", "overlay"]).default("video"),
          name: z.string().optional(),
        }),
      ),
      needsApproval: requiresApproval("add_track"),
      execute: async ({ type, name }) => {
        // Order is ALWAYS computed (even with an explicit name) so a new
        // track can never land on order 0 and collide with V1's ordering.
        const placement = nextTrackNameAndOrder(type);
        const track = createTrack(type, { name: name || placement.name, order: placement.order });
        const applied = await dispatchEditorCommand(addTrack(track));
        return { ok: applied === true, verified: applied === true, trackId: track.id, name: track.name, order: track.order };
      },
    }),

    add_tracks: tool({
      description:
        "Add several empty tracks at once (like the manual Add Tracks modal). type decides the group; count tracks to create; placement appends at the end of the group or inserts relative to a track.",
      inputSchema: zodSchema(
        z.object({
          type: z.enum(["video", "audio", "caption", "text", "overlay"]).default("video"),
          count: z.number().int().min(1).max(10).default(1),
          afterTrackId: z.string().optional(),
        }),
      ),
      needsApproval: requiresApproval("add_tracks"),
      execute: async ({ type, count, afterTrackId }) => {
        const created: { trackId: string; name: string }[] = [];
        let anchorId: string | null = null;
        if (afterTrackId) {
          const r = resolveTrackRef(afterTrackId);
          if (r.ok === false) return r;
          anchorId = r.id;
        }
        const group = TYPE_TO_GROUP[type];
        const lanes = Object.values(engineStore.getState().tracks)
          .filter(t => getTrackGroup(t) === group).sort((a, b) => a.order - b.order);
        const anchorIdx = anchorId ? lanes.findIndex(t => t.id === anchorId) : -1;
        if (anchorId && anchorIdx < 0) return { ok: false, error: "Anchor must belong to the requested track group." };
        const placement = nextTrackNameAndOrder(type);
        const prefix = TYPE_TO_PREFIX[type];
        let number = Number(placement.name.slice(prefix.length));
        const taken = new Set(lanes.map(t => t.name));
        const tracks = Array.from({ length: count }, (_, i) => {
          while (taken.has(`${prefix}${number}`)) number++;
          const name = `${prefix}${number++}`;
          taken.add(name);
          return createTrack(type, { name, order: placement.order + i });
        });
        tracks.forEach(t => created.push({ trackId: t.id, name: t.name }));
        const commands: EditorCommand[] = tracks.map(addTrack);
        if (anchorId) {
          const ordered = [...lanes.slice(0, anchorIdx + 1), ...tracks, ...lanes.slice(anchorIdx + 1)];
          const renumber = renumberCommands(ordered);
          for (const command of renumber) {
            if (command.type !== "UPDATE_TRACK" || !command.payload.name) continue;
            const entry = created.find(t => t.trackId === command.payload.trackId);
            if (entry) entry.name = command.payload.name;
          }
          commands.push(...renumber);
        }
        const applied = await dispatchEditorCommands(commands);
        return { ok: applied === true, verified: applied === true, created: applied ? created : [] };
      },
    }),

    delete_track: tool({
      description:
        "Delete a track and every clip on it. Identify by id or name (e.g. 'V2'). This is destructive.",
      inputSchema: zodSchema(z.object({ trackId: z.string().optional(), name: z.string().optional() })),
      needsApproval: requiresApproval("delete_track"),
      execute: async ({ trackId, name }) => {
        const r = resolveTrackRef(trackId ?? name);
        if (r.ok === false) return r;
        const id = (r as any).id as string;
        const applied = await dispatchEditorCommand(removeTrack(id));
        return { ok: applied === true, verified: applied === true, trackId: id, removedTracks: applied ? 1 : 0 };
      },
    }),

    insert_track: tool({
      description:
        "Insert a new track of the same type directly above or below an existing track. type optional (defaults to the source track's type).",
      inputSchema: zodSchema(
        z.object({
          trackId: z.string().optional(),
          name: z.string().optional(),
          position: z.enum(["above", "below"]).default("below"),
          type: z.enum(["video", "audio", "caption", "text", "overlay"]).optional(),
        }),
      ),
      needsApproval: requiresApproval("insert_track"),
      execute: async ({ trackId, name, position, type }) => {
        const r = resolveTrackRef(trackId ?? name);
        if (r.ok === false) return r;
        const id = (r as any).id as string;
        const track = engineStore.getState().tracks[id];
        if (!track) return { ok: false, error: "Track not found." };
        const newType = type ?? (track.type as any);
        if (TYPE_TO_GROUP[newType] !== getTrackGroup(track))
          return { ok: false, error: "The inserted track must belong to the anchor's group." };
        // Allocate the track before building the ordered native batch.
        const placement = nextTrackNameAndOrder(newType);
        const newTrack = createTrack(newType, placement);

        // Re-sort the group with the new track placed adjacent to the anchor,
        // then rebuild contiguous orders (and auto-names only).
        const lanes = Object.values(engineStore.getState().tracks)
          .filter((t) => getTrackGroup(t) === getTrackGroup(track))
          .sort((a, b) => (a.order ?? 0) - (b.order ?? 0));
        const withoutNew = lanes.filter((t) => t.id !== newTrack.id);
        const srcIdx = withoutNew.findIndex((t) => t.id === id);
        const insertAt = position === "above" ? srcIdx : srcIdx + 1;
        withoutNew.splice(insertAt, 0, newTrack);
        const applied = await dispatchEditorCommands([addTrack(newTrack), ...renumberCommands(withoutNew)]);
        return { ok: applied === true, verified: applied === true, trackId: newTrack.id, order: insertAt };
      },
    }),

    reorder_track: tool({
      description:
        "Move a track to a new vertical position (0 = top). Re-numbers the track names in its group (e.g. V1, V2…) to stay contiguous.",
      inputSchema: zodSchema(
        z.object({
          trackId: z.string().optional(),
          name: z.string().optional(),
          toIndex: z.number().int().min(0),
        }),
      ),
      needsApproval: requiresApproval("reorder_track"),
      execute: async ({ trackId, name, toIndex }) => {
        const r = resolveTrackRef(trackId ?? name);
        if (r.ok === false) return r;
        const id = (r as any).id as string;
        const tracks = engineStore.getState().tracks;
        const target = tracks[id];
        if (!target) return { ok: false, error: "Track not found." };
        const lanes = (Object.values(tracks) as any[])
          .filter((t) => getTrackGroup(t) === getTrackGroup(target))
          .sort((a, b) => (a.order ?? 0) - (b.order ?? 0));
        const fromIdx = lanes.findIndex((t) => t.id === id);
        if (fromIdx === -1) return { ok: false, error: "Track not found." };
        const [moved] = lanes.splice(fromIdx, 1);
        const clamped = Math.max(0, Math.min(toIndex, lanes.length));
        lanes.splice(clamped, 0, moved);
        // ONE ordered native batch: the group re-sorts as one gesture.
        const applied = await dispatchEditorCommands(renumberCommands(lanes));
        return { ok: applied === true, verified: applied === true, trackId: id, order: clamped };
      },
    }),
  };
}
