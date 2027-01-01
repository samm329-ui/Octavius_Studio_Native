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
import { resolveClipStrict, resolutionError } from "./resolve";
import { requiresApproval } from "./approval-policy";
import { dispatchEditorCommand, dispatchEditorCommands } from "@/features/editor/ai/runtime/scoped-dispatch";
import type { EditorCommand } from "@/features/editor/engine/engine-core";

export function buildTextTools() {
  return {
    add_text: tool({
      description:
        "Add a text title/credit clip to the timeline. A text track is created automatically when none exists. Set startMs/durationMs, fontSize, color (hex), fontFamily and textAlign.",
      inputSchema: zodSchema(
        z.object({
          text: z.string().min(1),
          startMs: z.number().optional(),
          durationMs: z.number().optional(),
          fontSize: z.number().optional(),
          color: z.string().optional(),
          fontFamily: z.string().optional(),
          textAlign: z.enum(["left", "center", "right"]).optional(),
          trackId: z.string().optional(),
        }),
      ),
      needsApproval: requiresApproval("add_text"),
      execute: async ({ text, startMs, durationMs, fontSize, color, fontFamily, textAlign, trackId }) => {
        const state = engineStore.getState();
        const commands: EditorCommand[] = [];
        let targetTrackId = trackId ?? Object.values(state.tracks).find((t) => t.type === "text" || t.group === "text")?.id;
        if (!targetTrackId) {
          const track = createTrack("text", { name: "T1", order: 0 });
          commands.push(addTrack(track));
          targetTrackId = track.id;
        }

        const from = startMs ?? state.ui?.playheadTime ?? 0;
        const dur = durationMs ?? 5000;
        const clipId = nanoid();
        const clip: Clip = {
          id: clipId,
          type: "text",
          trackId: targetTrackId,
          name: text.slice(0, 40),
          display: { from, to: from + dur },
          trim: { from: 0, to: dur },
          transform: { x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5 },
          details: {
            text,
            fontSize: fontSize ?? 80,
            color: color ?? "#ffffff",
            fontFamily: fontFamily ?? "Inter",
            textAlign: textAlign ?? "center",
          },
          appliedEffects: [],
          effectIds: [],
          keyframeIds: [],
        };
        commands.push(addClip(clip, targetTrackId));
        const applied = await dispatchEditorCommands(commands);
        if (applied !== true) return { ok: false, error: "Native text creation could not be confirmed." };
        void dispatchEditorCommand(setSelection([clipId]));
        return {
          ok: true,
          verified: true,
          clipId,
          trackId: targetTrackId,
          display: { from, to: from + dur },
        };
      },
    }),

    update_text: tool({
      description:
        "Update the content or style of a text clip. Identify it by clipId (or use the selected clip). Only the provided fields change; other details are preserved. Accepts font styling (fontWeight, fontStyle, textDecoration, textTransform, letterSpacing, wordSpacing, lineHeight), and a free-form `details` object for background (boxColor/boxBackgroundEnabled/boxOpacity/boxPaddingX/boxPaddingY/boxRadius), stroke/outline/shadow/glow effects, gradient, and animation fields.",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          text: z.string().optional(),
          fontSize: z.number().optional(),
          color: z.string().optional(),
          fontFamily: z.string().optional(),
          textAlign: z.enum(["left", "center", "right"]).optional(),
          fontWeight: z.string().optional(),
          fontStyle: z.string().optional(),
          textDecoration: z.string().optional(),
          textTransform: z.string().optional(),
          letterSpacing: z.string().optional(),
          wordSpacing: z.string().optional(),
          lineHeight: z.string().optional(),
          details: z.record(z.any()).optional(),
        }),
      ),
      needsApproval: requiresApproval("update_text"),
      execute: async ({ clipId, text, fontSize, color, fontFamily, textAlign, fontWeight, fontStyle, textDecoration, textTransform, letterSpacing, wordSpacing, lineHeight, details }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const patch: Record<string, unknown> = {};
        if (text !== undefined) patch.text = text;
        if (fontSize !== undefined) patch.fontSize = fontSize;
        if (color !== undefined) patch.color = color;
        if (fontFamily !== undefined) patch.fontFamily = fontFamily;
        if (textAlign !== undefined) patch.textAlign = textAlign;
        if (fontWeight !== undefined) patch.fontWeight = fontWeight;
        if (fontStyle !== undefined) patch.fontStyle = fontStyle;
        if (textDecoration !== undefined) patch.textDecoration = textDecoration;
        if (textTransform !== undefined) patch.textTransform = textTransform;
        if (letterSpacing !== undefined) patch.letterSpacing = letterSpacing;
        if (wordSpacing !== undefined) patch.wordSpacing = wordSpacing;
        if (lineHeight !== undefined) patch.lineHeight = lineHeight;
        if (details !== undefined) Object.assign(patch, details);
        // Merge with existing details so we don't clobber other text properties.
        const existing = (engineStore.getState().clips[r.match.id]?.details ?? {}) as Record<string, unknown>;
        const applied = await dispatchEditorCommand(updateDetails(r.match.id, { ...existing, ...patch }));
        if (applied !== true) return { ok: false, error: "Native text update could not be confirmed." };
        return { ok: true, verified: true, clipId: r.match.id, updated: patch };
      },
    }),
  };
}
