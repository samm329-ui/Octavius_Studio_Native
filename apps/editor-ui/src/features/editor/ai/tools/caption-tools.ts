import { tool, zodSchema } from "ai";
import { z } from "zod";
import {
  engineStore,
  createTrack,
  addTrack,
  addClip,
  setSelection,
  updateDetails,
  nanoid,
  type Clip,
} from "@/features/editor/engine";
import type { EditorCommand } from "@/features/editor/engine/engine-core";
import {
  dispatchEditorCommand,
  dispatchEditorCommands,
} from "@/features/editor/ai/runtime/scoped-dispatch";
import { resolveClipStrict, resolutionError } from "./resolve";
import { requiresApproval } from "./approval-policy";

/**
 * Build a caption clip on the subtitle (S) track, auto-creating the track if
 * needed. The ADD_TRACK command (when one is minted) is PUSHED into `cmds`
 * rather than dispatched immediately, so the caller can send track + clip as
 * ONE ordered native batch — the Rust reducer declines an ADD_CLIP whose lane
 * does not exist yet, and a direct engineStore write never reached Rust at all.
 */
function ensureCaptionTrack(cmds: EditorCommand[]): string {
  const state = engineStore.getState();
  const existing = Object.values(state.tracks).find((t) => t.type === "caption" || t.group === "subtitle");
  if (existing) return existing.id;
  const track = createTrack("caption", { name: "S1", order: 0 });
  cmds.push(addTrack(track));
  return track.id;
}

export function buildCaptionTools() {
  return {
    add_caption: tool({
      description:
        "Add a caption/subtitle clip onto the subtitle (S) track. The S track is created automatically if it doesn't exist. This is the manual way to add captions (no transcription backend needed). Set startMs/durationMs, text, and optional styling.",
      inputSchema: zodSchema(
        z.object({
          text: z.string().min(1),
          startMs: z.number().optional(),
          durationMs: z.number().optional(),
          fontSize: z.number().optional(),
          color: z.string().optional(),
          fontFamily: z.string().optional(),
          textAlign: z.enum(["left", "center", "right"]).optional(),
          background: z.string().optional(),
          backgroundEnabled: z.boolean().optional(),
        }),
      ),
      needsApproval: requiresApproval("add_caption"),
      execute: async ({ text, startMs, durationMs, fontSize, color, fontFamily, textAlign, background, backgroundEnabled }) => {
        const state = engineStore.getState();
        const createCmds: EditorCommand[] = [];
        const trackId = ensureCaptionTrack(createCmds);
        const from = startMs ?? state.ui?.playheadTime ?? 0;
        const dur = durationMs ?? 3000;
        const clipId = nanoid();
        const clip: Clip = {
          id: clipId,
          type: "caption",
          trackId,
          name: text.slice(0, 40),
          display: { from, to: from + dur },
          trim: { from: 0, to: dur },
          transform: { x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5 },
          details: {
            text,
            fontSize: fontSize ?? 64,
            color: color ?? "#ffffff",
            fontFamily: fontFamily ?? "Inter",
            textAlign: textAlign ?? "center",
            boxBackgroundEnabled: backgroundEnabled ?? Boolean(background),
            boxColor: background ?? "#000000",
          },
          appliedEffects: [],
          effectIds: [],
          keyframeIds: [],
        };
        createCmds.push(addClip(clip, trackId));
        const applied = await dispatchEditorCommands(createCmds);
        if (applied !== true) return { ok: false, error: "Native caption creation could not be confirmed." };
        void dispatchEditorCommand(setSelection([clipId]));
        return { ok: true, verified: true, clipId, trackId, display: { from, to: from + dur } };
      },
    }),

    update_caption: tool({
      description:
        "Edit a caption clip's text and styling. Identify by clipId or a natural-language reference (e.g. 'the caption at 5s'). Unknown fields are merged with existing details so other styling is preserved.",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          text: z.string().optional(),
          fontSize: z.number().optional(),
          color: z.string().optional(),
          fontFamily: z.string().optional(),
          textAlign: z.enum(["left", "center", "right"]).optional(),
          background: z.string().optional(),
          backgroundEnabled: z.boolean().optional(),
          boxOpacity: z.number().optional(),
          boxPaddingX: z.number().optional(),
          boxPaddingY: z.number().optional(),
          boxRadius: z.number().optional(),
          letterSpacing: z.string().optional(),
          lineHeight: z.string().optional(),
          fontWeight: z.string().optional(),
          fontStyle: z.string().optional(),
        }),
      ),
      needsApproval: requiresApproval("update_caption"),
      execute: async ({ clipId, ...rest }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Caption clip not found." };
        const patch: Record<string, unknown> = {};
        for (const [k, v] of Object.entries(rest)) {
          if (v !== undefined) {
            if (k === "background") patch.boxColor = v;
            else if (k === "backgroundEnabled") patch.boxBackgroundEnabled = v;
            else patch[k] = v;
          }
        }
        const existing = (engineStore.getState().clips[r.match.id]?.details ?? {}) as Record<string, unknown>;
        // Routed through the facade so the native preview sees the caption
        // edit; a direct engineStore write updates the timeline only.
        const applied = await dispatchEditorCommand(updateDetails(r.match.id, { ...existing, ...patch }));
        if (applied !== true) return { ok: false, error: "Native caption update could not be confirmed." };
        return { ok: true, verified: true, clipId: r.match.id, updated: patch };
      },
    }),
  };
}
