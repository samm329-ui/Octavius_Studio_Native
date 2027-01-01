import { dispatchEditorCommand } from "@/features/editor/ai/runtime/scoped-dispatch";
/**
 * Agent meta-tools + speed ramping.
 * - undo/redo at TASK granularity (one agent request = one logical op)
 * - usage/cost and context introspection
 * - set_speed_ramp: keyframed timeRemap (the engine integrates speed → source time)
 */
import { tool, zodSchema } from "ai";
import { z } from "zod";
import {
	agentRunHistory,
	agentSessionUsage,
	getActiveAgentTask,
	redoAgentTask,
	undoLastAgentTask,
} from "../runtime/agent-tasks";
import { buildProjectDigest, digestTokenCost } from "../runtime/context-digest";
import { requiresApproval } from "./approval-policy";
import { resolutionError, resolveClipStrict } from "./resolve";

export function buildAgentTools() {
	return {
		undo_agent_task: tool({
			description:
				"Undo the agent's LAST COMPLETED TASK as a whole — every edit from that request reverts in one step. Use this instead of plain undo when reverting something the agent just did across multiple actions.",
			inputSchema: zodSchema(z.object({})),
			needsApproval: requiresApproval("undo_agent_task"),
			execute: async () => {
				const r = await undoLastAgentTask();
				if (!r.ok) return { ok: false, error: r.error };
				return { ok: true, verified: true, revertedTask: r.description };
			},
		}),

		redo_agent_task: tool({
			description:
				"Re-apply the most recently un-done agent task (counterpart of undo_agent_task).",
			inputSchema: zodSchema(z.object({})),
			needsApproval: requiresApproval("redo_agent_task"),
			execute: async () => {
				const r = await redoAgentTask();
				if (!r.ok) return { ok: false, error: r.error };
				return { ok: true, verified: true, reAppliedTask: r.description };
			},
		}),

		get_agent_usage: tool({
			description:
				"Report this session's agent usage: runs, steps, tool calls, input/output tokens. Cost estimates appear in the UI when the model's pricing is known.",
			inputSchema: zodSchema(z.object({})),
			needsApproval: requiresApproval("get_agent_usage"),
			execute: async () => {
				const s = agentSessionUsage();
				const recent = agentRunHistory()
					.slice(-3)
					.map((r) => ({
						request: r.request.slice(0, 80),
						status: r.status,
						model: r.model,
						tokensIn: r.inputTokens,
						tokensOut: r.outputTokens,
						steps: r.steps,
					}));
				return { ok: true, session: s, recentRuns: recent };
			},
		}),

		get_context: tool({
			description:
				"Inspect your own live context: a digest of the current editor state (playhead, selection, tracks, recent runs) and its token size. Use to re-sync after large edits.",
			inputSchema: zodSchema(z.object({})),
			needsApproval: requiresApproval("get_context"),
			execute: async () => {
				const digest = buildProjectDigest();
				return {
					ok: true,
					digest,
					digestTokens: digestTokenCost(),
					activeTask: getActiveAgentTask()?.description ?? null,
				};
			},
		}),

		set_speed_ramp: tool({
			description:
				"Create a speed ramp on a clip: segments of {fromMs, toMs, ratePercent} over CLIP-LOCAL time (100% = normal, 50% = slow-mo, 200% = double). mode 'steps' = constant speed per segment (hard changes); 'smooth' = speed glides between segment rates. Also sets the clip's static playbackRate to 100 so the ramp governs.",
			inputSchema: zodSchema(
				z.object({
					clipId: z.string().optional(),
					mode: z.enum(["steps", "smooth"]).default("steps"),
					segments: z
						.array(
							z.object({
								fromMs: z.number().min(0),
								toMs: z.number(),
								ratePercent: z.number().min(1).max(1000),
							}),
						)
						.min(2),
				}),
			),
			needsApproval: requiresApproval("set_speed_ramp"),
			execute: async (raw) => {
				const clipId = raw.clipId as string | undefined;
				const mode = (raw.mode as "steps" | "smooth" | undefined) ?? "steps";
				const segments =
					(raw.segments as Array<{
						fromMs: number;
						toMs: number;
						ratePercent: number;
					}>) ?? [];
				if (!segments.length)
					return {
						ok: false,
						error:
							"Provide at least 2 segments (or 1 partial segment; the rest is filled with 100%).",
					};
				const r = resolveClipStrict(clipId);
				if (r.status === "ambiguous") return resolutionError(r, "clips");
				if (!r.match) return { ok: false, error: "Clip not found." };
				const clip = r.match;
				const applied = await dispatchEditorCommand({
					type: "SET_SPEED_RAMP", payload: { clipId: clip.id, mode, segments },
				});
				return { ok: applied === true, verified: applied === true, clipId: clip.id, mode, segments };
			},
		}),
	};
}
