import { tool, zodSchema } from "ai";
import { z } from "zod";
import {
  updateTransform,
  updateDetails,
  setVolume,
  setPlaybackRate,
} from "@/features/editor/engine";
import { resolveClipStrict, resolutionError } from "./resolve";
import { requiresApproval } from "./approval-policy";
import { dispatchEditorCommands } from "@/features/editor/ai/runtime/scoped-dispatch";
import type { EditorCommand } from "@/features/editor/engine/engine-core";

export function buildTransformTools() {
  return {
    update_clip_properties: tool({
      description:
        "Update a clip's geometry, opacity, audio, playback or color adjustments. Identify the clip by clipId or use the selected clip. Pass only the fields you want to change. UNITS: opacity 0-1 (1 = fully visible; also accepts 0-100, auto-converted); volume 0-2 where 1.0 = 100% (engine stores percent, converted for you); playbackRate 0.1-4 (1 = normal); rotate in degrees; scale 1 = 100%; crop values are percentages 0-100; brightness/contrast/saturation 100 = neutral, blur in px.",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          x: z.number().optional(),
          y: z.number().optional(),
          scaleX: z.number().optional(),
          scaleY: z.number().optional(),
          rotate: z.number().optional(),
          opacity: z.number().optional(),
          anchorX: z.number().optional(),
          anchorY: z.number().optional(),
          flipX: z.boolean().optional(),
          flipY: z.boolean().optional(),
          volume: z.number().min(0).max(2).optional(),
          playbackRate: z.number().optional(),
          cropLeft: z.number().optional(),
          cropRight: z.number().optional(),
          cropTop: z.number().optional(),
          cropBottom: z.number().optional(),
          brightness: z.number().optional(),
          contrast: z.number().optional(),
          saturation: z.number().optional(),
          blur: z.number().optional(),
          timeRemap: z.number().optional(),
          fadeInMs: z.number().min(0).optional(),
          fadeOutMs: z.number().min(0).optional(),
        }),
      ),
      needsApproval: requiresApproval("update_clip_properties"),
      execute: async ({ clipId, x, y, scaleX, scaleY, rotate, opacity, anchorX, anchorY, flipX, flipY, volume, playbackRate, cropLeft, cropRight, cropTop, cropBottom, brightness, contrast, saturation, blur, timeRemap, fadeInMs, fadeOutMs }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const id = r.match.id;
        const commands: EditorCommand[] = [];

        const transformPatch: Record<string, unknown> = {};
        if (x !== undefined) transformPatch.x = x;
        if (y !== undefined) transformPatch.y = y;
        if (scaleX !== undefined) transformPatch.scaleX = scaleX;
        if (scaleY !== undefined) transformPatch.scaleY = scaleY;
        if (rotate !== undefined) transformPatch.rotate = rotate;
        // Engine stores opacity 0-1 (see setOpacity in engine/commands.ts).
        // Values in (0,1] are identical in both 0-1 and 0-100 conventions;
        // anything > 1 must be a 0-100 percent value -> convert.
        if (opacity !== undefined) {
          transformPatch.opacity = opacity > 1 ? Math.max(0, Math.min(1, opacity / 100)) : Math.max(0, Math.min(1, opacity));
        }
        if (anchorX !== undefined) transformPatch.anchorX = anchorX;
        if (anchorY !== undefined) transformPatch.anchorY = anchorY;
        if (Object.keys(transformPatch).length) {
          commands.push(updateTransform(id, transformPatch as never));
        }

        // Flip + crop + adjustments + timeRemap live on details (the renderer reads details.flipX/Y).
        const detailsPatch: Record<string, unknown> = {};
        if (flipX !== undefined) detailsPatch.flipX = flipX;
        if (flipY !== undefined) detailsPatch.flipY = flipY;
        if (cropLeft !== undefined) detailsPatch.cropLeft = cropLeft;
        if (cropRight !== undefined) detailsPatch.cropRight = cropRight;
        if (cropTop !== undefined) detailsPatch.cropTop = cropTop;
        if (cropBottom !== undefined) detailsPatch.cropBottom = cropBottom;
        if (brightness !== undefined) detailsPatch.brightness = brightness;
        if (contrast !== undefined) detailsPatch.contrast = contrast;
        if (saturation !== undefined) detailsPatch.saturation = saturation;
        if (blur !== undefined) detailsPatch.blur = blur;
        if (timeRemap !== undefined) detailsPatch.timeRemap = timeRemap;
        if (fadeInMs !== undefined) detailsPatch.fadeInMs = fadeInMs;
        if (fadeOutMs !== undefined) detailsPatch.fadeOutMs = fadeOutMs;
        if (Object.keys(detailsPatch).length) {
          commands.push(updateDetails(id, detailsPatch));
        }

        // Engine stores volume 0-100 in details.volume (see setVolume; the
        // manual UI slider also caps at 100). The tool speaks 0-2 audio
        // convention (1.0 = 100% = engine max).
        let volumeApplied: number | undefined;
        if (volume !== undefined) {
          const percent = Math.max(0, Math.min(100, volume * 100));
          commands.push(setVolume(id, percent));
          volumeApplied = percent;
        }
        if (playbackRate !== undefined) commands.push(setPlaybackRate(id, playbackRate));

        if (!commands.length) return { ok: false, error: "No clip properties were supplied." };
        const applied = await dispatchEditorCommands(commands);
        return {
          ok: applied === true,
          verified: applied === true,
          clipId: id,
          changes: {
            ...transformPatch,
            ...detailsPatch,
            volumePercent: volumeApplied,
            playbackRate,
          },
        };
      },
    }),
  };
}
