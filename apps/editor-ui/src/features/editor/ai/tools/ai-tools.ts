import { tool, zodSchema } from "ai";
import { z } from "zod";
import {
  analyzeClipSpeechIslands,
  buildPreviewRegions,
  buildCutPlan,
} from "@/features/editor/engine/silence-detection";
import { applyAutoCutSilence, verifyAutoCutCoverage } from "@/features/editor/engine/silence-apply";
import { nativeContentRouter } from "@/features/editor/bridge/native-content-driver";
import type { Project } from "@/features/editor/engine/engine-core";
import { measureClipSpeechWindows } from "@/features/editor/engine/silence-native";
import { engineStore } from "@/features/editor/engine";
import { runTranscription } from "../utils/transcribe";
import type { AnalysisMode } from "@/features/editor/engine/silence-types";
import { resolveClipStrict, resolveUploadStrict, resolveUploadFile, resolutionError, resolveUploadCandidates } from "./resolve";
import { requiresApproval } from "./approval-policy";
import { needsInputResult } from "./preconditions";
import { SILENCE_INTENSITIES } from "./silence-modes";
import { isNativeShell } from "@/features/editor/bridge/native-event-bridge";

const INTENSITIES = SILENCE_INTENSITIES;
const LANGS = ["hi", "en", "hinglish"] as const;
const TRANSCRIBE_INTENSITIES = ["light", "medium", "aggressive"] as const;

export function buildAITools() {
  return {
    transcribe_media: tool({
      description:
        "Transcribe a media asset into word-level captions using the editor's built-in offline native engine (whisper.cpp; audio never leaves this machine and no Python service is started). Identify the asset by fileId or fileName. Set applyToTimeline=true to write the captions onto the subtitle track. language: pass it when the user states one; otherwise omit and the engine auto-detects. A verified local model must already be installed; long files may take a while.",
      inputSchema: zodSchema(
        z.object({
          fileId: z.string().optional(),
          fileName: z.string().optional(),
          wordsPerLine: z.number().optional(),
          intensity: z.enum(TRANSCRIBE_INTENSITIES).optional(),
          language: z.enum(LANGS).optional(),
          applyToTimeline: z.boolean().optional(),
        }),
      ),
      needsApproval: requiresApproval("transcribe_media"),
      execute: async ({
        fileId,
        fileName,
        wordsPerLine,
        intensity,
        language,
        applyToTimeline,
      }) => {
        const r = resolveUploadStrict(fileId ?? fileName);
        if (r.status === "ambiguous") return resolutionError(r, "media assets");
        if (!r.match) {
          // Locked plan 05.4: several plausible assets are a QUESTION, never
          // "Media asset not found." Listing them lets "the second one" resume.
          const state = engineStore.getState();
          const ask = resolveUploadCandidates(
            state.uploads,
            state.ui?.selection?.[0] ?? null,
          );
          if (ask) {
            return needsInputResult({
              tool: "transcribe_media",
              kind: "selection",
              resolved: {},
              missing: ["fileId"],
              question: ask.question,
              candidates: ask.candidates,
            });
          }
          return {
            ok: false,
            error:
              "I could not find that media asset. It may not be imported yet — import it into Project Media first, or name an existing file.",
          };
        }
        const upload = r.match;
        const file = await resolveUploadFile(upload);
        if (!file) {
          return {
            ok: false,
            error:
              "Could not recover a playable file for this asset (it is neither in memory nor persisted in OPFS).",
          };
        }
        const result = await runTranscription(file, upload.id, {
          wordsPerLine,
          intensity,
          language,
          applyToTimeline,
        });
        return {
          ...result,
          mediaId: upload.id,
          persistStatus: upload.persistStatus ?? null,
        };
      },
    }),

    analyze_silence: tool({
      description:
        "Analyze a clip for silent / dead-air regions WITHOUT modifying the timeline. Identify the clip by clipId or use the selected clip. Returns the silence gaps and how much time could be removed. `mode` is a USER DECISION: if missing, this tool asks how aggressively to measure instead of guessing.",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          mode: z.enum(INTENSITIES).optional(),
        }),
      ),
      needsApproval: requiresApproval("analyze_silence"),
      execute: async ({ clipId, mode }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) {
          return {
            ok: false,
            error:
              "Clip not found. Select a clip on the timeline or name one (e.g. \"the second clip on V2\").",
          };
        }
        const clip = r.match;
        // Read-only: asking costs nothing and keeps the same contract as
        // remove_silence, but this tool never mutates in any case.
        if (mode == null) {
          return needsInputResult({
            tool: "analyze_silence",
            kind: "clarification",
            resolved: { clipId: clip.id },
            missing: ["mode"],
            question:
              "How aggressively should I measure silence — conservative, balanced, or aggressive?",
            choices: [...INTENSITIES],
          });
        }
        let measured;
        try {
          measured = await measureClipSpeechWindows(
            clip,
            clip.display.to - clip.display.from,
          );
        } catch (err) {
          return {
            ok: false,
            error: err instanceof Error ? err.message : "Could not measure this clip natively.",
          };
        }
        let result;
        try {
          result = await analyzeClipSpeechIslands(
            clip.id,
            mode as AnalysisMode,
            measured.windows,
          );
        } catch (err) {
          return {
            ok: false,
            error: err instanceof Error ? err.message : "Silence analysis failed.",
          };
        }
        return {
          ok: true,
          verified: true,
          changed: false,
          clipId: clip.id,
          mode,
          totalDurationMs: result.totalDurationMs,
          removableDurationMs: result.removableDurationMs,
          removablePercentage: Math.round(result.removablePercentage),
          gaps: result.gapRegions.map((g) => ({
            startMs: g.startMs,
            endMs: g.endMs,
            type: g.type,
          })),
        };
      },
    }),

    remove_silence: tool({
      description:
        "Remove silent / dead-air regions from a clip by cutting and rippling the timeline. Identify the clip by clipId or use the selected clip. `mode` is a USER DECISION: if it is missing, this tool returns needsInput and asks how aggressively to cut instead of guessing. Destructive.",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          mode: z.enum(INTENSITIES).optional(),
        }),
      ),
      needsApproval: requiresApproval("remove_silence"),
      execute: async ({ clipId, mode }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) {
          return {
            ok: false,
            error:
              "Clip not found. Select a clip on the timeline or name one (e.g. \"the second clip on V2\").",
          };
        }
        const clip = r.match;
        // INVARIANT E: `mode` is a user-choice field. Never default it — a
        // wrong aggressiveness setting silently destroys pauses the editor
        // wanted. Ask instead, and let the run resume with the answer.
        if (mode == null) {
          return needsInputResult({
            tool: "remove_silence",
            kind: "clarification",
            resolved: { clipId: clip.id },
            missing: ["mode"],
            question:
              "How aggressively should I remove the silence — conservative, balanced, or aggressive?",
            choices: [...INTENSITIES],
          });
        }
        let measured;
        try {
          measured = await measureClipSpeechWindows(
            clip,
            clip.display.to - clip.display.from,
          );
        } catch (err) {
          return {
            ok: false,
            error: err instanceof Error ? err.message : "Could not measure this clip natively.",
          };
        }
        let analysis;
        try {
          analysis = await analyzeClipSpeechIslands(
            clip.id,
            mode as AnalysisMode,
            measured.windows,
          );
        } catch (err) {
          return {
            ok: false,
            error: err instanceof Error ? err.message : "Silence analysis failed.",
          };
        }
        const previewRegions = buildPreviewRegions(analysis);
        const cutPlan = buildCutPlan(previewRegions, analysis.totalDurationMs);
        let applied: boolean | null;
        try {
          applied = await applyAutoCutSilence(clip, cutPlan, engineStore, measured.projectGeneration);
        } catch (error) {
          return { ok: false, verified: false, error: error instanceof Error ? error.message : String(error) };
        }
        if (
          isNativeShell() &&
          (applied === false || (applied === null && cutPlan.cutCount > 0))
        ) {
          return {
            ok: false,
            verified: false,
            error: "Silence cut was not applied by the native store.",
            clipId: clip.id,
          };
        }
        // INVARIANT I: verify by RE-READING state, never by declaration.
        const envelope = isNativeShell() ? await nativeContentRouter.getProjectEnvelope?.() : null;
        const after = envelope ? envelope.project as unknown as Project : engineStore.getState();
        const verified = (!isNativeShell() || !!envelope) &&
          verifyAutoCutCoverage(clip, cutPlan, after);
        return {
          ok: true,
          verified,
          changed: cutPlan.cutCount > 0,
          clipId: clip.id,
          mode,
          finalDurationMs: cutPlan.finalDurationMs,
          removedMs: cutPlan.originalDurationMs - cutPlan.finalDurationMs,
          cutCount: cutPlan.cutCount,
        };
      },
    }),
  };
}
