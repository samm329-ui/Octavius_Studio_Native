import { tool, zodSchema } from "ai";
import { z } from "zod";
import {
  engineStore,
  setCanvas,
  setFps,
  setBackground,
  setTimelinePlaybackRate,
} from "@/features/editor/engine";
import { requiresApproval } from "./approval-policy";
import { driveNativeTransport } from "@/features/editor/player/native-transport-driver";
import { dispatchEditorCommand } from "@/features/editor/ai/runtime/scoped-dispatch";

export function buildSequenceTools() {
  return {
    set_canvas_size: tool({
      description:
        "Change the project canvas (sequence) resolution, e.g. 1920x1080 or 1080x1920 for vertical. Both values in pixels.",
      inputSchema: zodSchema(
        z.object({
          width: z.number().int().min(16).max(7680),
          height: z.number().int().min(16).max(4320),
        }),
      ),
      needsApproval: requiresApproval("set_canvas_size"),
      execute: async ({ width, height }) => {
        const applied = await dispatchEditorCommand(setCanvas(width, height));
        return { ok: applied === true, verified: applied === true, width, height };
      },
    }),

    set_fps: tool({
      description: "Change the sequence frame rate (1-120 fps). Common: 24, 25, 30, 60.",
      inputSchema: zodSchema(
        z.object({ fps: z.number().int().min(1).max(120) }),
      ),
      needsApproval: requiresApproval("set_fps"),
      execute: async ({ fps }) => {
        const applied = await dispatchEditorCommand(setFps(fps));
        return { ok: applied === true, verified: applied === true, fps };
      },
    }),

    set_background: tool({
      description:
        "Set the canvas background. type 'color' + value as a hex color (e.g. '#101114'), or type 'image' + value as a media fileName from the project.",
      inputSchema: zodSchema(
        z.object({
          type: z.enum(["color", "image"]),
          value: z.string().min(1),
        }),
      ),
      needsApproval: requiresApproval("set_background"),
      execute: async ({ type, value }) => {
        let resolved = value;
        if (type === "image") {
          const upload = Object.values(engineStore.getState().uploads ?? {}).find(
            (u: any) => u.fileName === value || u.id === value,
          ) as any;
          if (!upload) return { ok: false, error: `No media asset named "${value}" — use a fileName from get_media_assets.` };
          resolved = upload.url ?? upload.src ?? value;
        }
        const applied = await dispatchEditorCommand(setBackground({ type, value: resolved }));
        return { ok: applied === true, verified: applied === true, type, value: resolved };
      },
    }),

    set_timeline_playback_rate: tool({
      description:
        "Change the PREVIEW playback speed (1 = normal, 2 = double speed, 0.5 = half). This is scrub/review speed, not a clip's own speed.",
      inputSchema: zodSchema(
        z.object({ rate: z.number().min(0.1).max(4) }),
      ),
      needsApproval: requiresApproval("set_timeline_playback_rate"),
      execute: async ({ rate }) => {
        void dispatchEditorCommand(setTimelinePlaybackRate(rate));
        // Phase 3: the native clock holds its own rate — drive it too.
        driveNativeTransport({ type: "rate", rate });
        return { ok: true, verified: true, rate };
      },
    }),
  };
}
