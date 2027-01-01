/**
 * Agent tasks group edits in native history. The UI retains task labels and
 * revision fences for task-level undo and redo.
 */
import { browserService } from "@/features/browser-agent";
import {
	phraseFor,
	pushActivity,
	recycledTabMessage,
} from "@/features/browser-agent/activity-feed";
import {
	projectAct,
	projectPerceive,
} from "@/features/browser-agent/perception-projection";
import type { PageModel } from "@/features/browser-agent/types";
import { engineStore } from "@/features/editor/engine";
import { nativeContentRouter, type RevisionFence } from "../../bridge/native-content-driver";
import { invokeNative, isNativeShell } from "../../bridge/native-event-bridge";
import { drainPendingNativeDispatches } from "../../bridge/dispatch-facade";
import { setAgentEditScope } from "./scoped-dispatch";
import type { ToolSet } from "ai";
import {
	type PendingCandidate,
	type PendingKind,
	createPending,
	getPendingForRun,
} from "./pending-tasks";

export type AgentToolMetadata = {
	mutatesEditor: boolean;
	mutatesBrowser: boolean;
	requiresFreshObservation: boolean;
};

export interface AgentTaskOp {
	tool: string;
	ok: boolean;
	at: number;
}

export interface AgentTaskRecord {
	id: string;
	runId: string | null;
	description: string;
	model: string | null;
	provider: string | null;
	startedAt: number;
	endedAt: number | null;
	status: "open" | "completed" | "aborted" | "error";
	ops: AgentTaskOp[];
	/** Native revision at which this task can be undone or redone. */
	fence: RevisionFence | null;
	previousTaskId: string | null;
	inputTokens: number;
	outputTokens: number;
}

export interface AgentRunRecord {
	id: string;
	request: string;
	model: string | null;
	provider: string | null;
	startedAt: number;
	endedAt: number | null;
	status: "open" | "completed" | "aborted" | "error";
	inputTokens: number;
	outputTokens: number;
	steps: number;
	toolCalls: number;
	taskIds: string[];
}

const MAX_TASK_HISTORY = 50;
const MAX_RUN_HISTORY = 100;

interface RuntimeState {
	activeTask: AgentTaskRecord | null;
	activeRun: AgentRunRecord | null;
	batchOpen: boolean;
	editorMutated: boolean;
	taskHistory: AgentTaskRecord[];
	taskRedoStack: AgentTaskRecord[];
	runHistory: AgentRunRecord[];
}

const runtime: RuntimeState = {
	activeTask: null,
	activeRun: null,
	batchOpen: false,
	editorMutated: false,
	taskHistory: [],
	taskRedoStack: [],
	runHistory: [],
};

let internalUndoOp = false;
let pendingTaskClose: Promise<void> = Promise.resolve();
let taskHistoryBusy = false;
let taskStartFence: RevisionFence | null = null;
let taskScopeId: string | null = null;
function sameFence(a: RevisionFence | null, b: RevisionFence | null): boolean {
	return !!a && !!b && a.epoch === b.epoch && a.revision === b.revision;
}

// Any non-agent dispatch invalidates the task redo stack (state diverged).
engineStore.subscribe(() => {
	if (internalUndoOp) return;
	if (runtime.taskRedoStack.length) runtime.taskRedoStack = [];
});

function genId(prefix: string): string {
	return `${prefix}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
}

// â”€â”€ Task lifecycle â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

export function beginAgentTask(
	description: string,
	meta?: {
		runId?: string | null;
		model?: string | null;
		provider?: string | null;
	},
): AgentTaskRecord {
	if (runtime.activeTask) return runtime.activeTask;
	const task: AgentTaskRecord = {
		id: genId("task"),
		runId: meta?.runId ?? null,
		description,
		model: meta?.model ?? null,
		provider: meta?.provider ?? null,
		startedAt: Date.now(),
		endedAt: null,
		status: "open",
		ops: [],
		fence: null,
		previousTaskId: null,
		inputTokens: 0,
		outputTokens: 0,
	};
	runtime.activeTask = task;
	runtime.editorMutated = false;
	return task;
}

export function endAgentTask(
	status: "completed" | "aborted" | "error",
	usage?: { inputTokens?: number; outputTokens?: number },
): AgentTaskRecord | null {
	const task = runtime.activeTask;
	if (!task) return null;
	if (runtime.batchOpen) {
		engineStore.endBatch();
		runtime.batchOpen = false;
		const startFence = taskStartFence;
		taskStartFence = null;
    const scopeId = taskScopeId;
    taskScopeId = null;
    setAgentEditScope();
    pendingTaskClose = (scopeId ? nativeContentRouter.finishEditScope(scopeId, status === "completed") : Promise.resolve(null)).then(async fence => {
			if (status !== "completed" || !fence) {
				if (status !== "completed") await refreshNativeTaskProjection();
				return;
			}
			task.fence = fence;
			const previous = runtime.taskHistory.at(-1);
			task.previousTaskId = previous && sameFence(previous.fence, startFence) ? previous.id : null;
			runtime.taskHistory.push(task);
			if (runtime.taskHistory.length > MAX_TASK_HISTORY) runtime.taskHistory.shift();
			runtime.taskRedoStack = [];
		}).catch(async error => {
      task.status = "error";
      console.error("[agent history] native scope close failed; edits may remain individually undoable", error);
      await refreshNativeTaskProjection();
    });
	}
	task.status = status;
	task.endedAt = Date.now();
	if (usage) {
		task.inputTokens = usage.inputTokens ?? task.inputTokens;
		task.outputTokens = usage.outputTokens ?? task.outputTokens;
	}
	runtime.activeTask = null;
	syncRunFromTask(task);
	return task;
}

export function getActiveAgentTask(): AgentTaskRecord | null {
	return runtime.activeTask;
}

export function agentTaskHistory(): readonly AgentTaskRecord[] {
	return runtime.taskHistory;
}

// Task history holds native fences and labels only. The Rust history owns the edits.
async function refreshNativeTaskProjection(): Promise<void> {
	const { nativePersistenceClient } = await import("../../bridge/native-persistence-client");
	const { hydrateFromNativeProject } = await import("../../bridge/native-authority-hydrate");
	const project = await nativePersistenceClient.getProject();
	if (!project) throw new Error("Native project refresh unavailable");
	await hydrateFromNativeProject(project);
}

export interface AgentHistoryDeps {
	restore: (fence: RevisionFence, redo: boolean) => Promise<RevisionFence | null>;
}
const nativeTaskHistory: AgentHistoryDeps = {
	restore: async (expectedFence, redo) => {
		const result = invokeNative<RevisionFence>("octavius_history_fenced", { expectedFence, redo });
		return result ? await result : null;
	},
};

async function restoreAgentHistory(redo: boolean, deps: AgentHistoryDeps): Promise<{
	ok: boolean; description?: string; error?: string;
}> {
	await pendingTaskClose;
	if (runtime.activeTask || taskHistoryBusy) return { ok: false, error: "An agent task or history operation is still running." };
	const from = redo ? runtime.taskRedoStack : runtime.taskHistory;
	const to = redo ? runtime.taskHistory : runtime.taskRedoStack;
	const task = from.at(-1);
	if (!task?.fence) return { ok: false, error: redo ? "No agent task to redo." : "No completed agent task to undo." };
	taskHistoryBusy = true;
	internalUndoOp = true;
	try {
		const fence = await deps.restore(task.fence, redo);
		if (!fence) return { ok: false, error: "Native history is unavailable or empty." };
		from.pop();
		task.fence = fence;
		to.push(task);
		if (redo) {
			const next = runtime.taskRedoStack.at(-1);
			if (next?.previousTaskId === task.id) next.fence = fence;
		} else {
			const previous = runtime.taskHistory.at(-1);
			if (previous?.id === task.previousTaskId) previous.fence = fence;
		}
		try { await refreshNativeTaskProjection(); }
		catch (error) { console.error("[agent history] projection refresh failed", error); }
		return { ok: true, description: task.description };
	} catch (error) {
		return { ok: false, error: error instanceof Error ? error.message : String(error) };
	} finally {
		internalUndoOp = false;
		taskHistoryBusy = false;
	}
}
export function undoLastAgentTask(deps: AgentHistoryDeps = nativeTaskHistory) {
	return restoreAgentHistory(false, deps);
}
export function redoAgentTask(deps: AgentHistoryDeps = nativeTaskHistory) {
	return restoreAgentHistory(true, deps);
}

// â”€â”€ Run ledger â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

export function beginAgentRun(
	request: string,
	meta?: { model?: string | null; provider?: string | null },
): AgentRunRecord {
	if (runtime.activeRun) endAgentRun("aborted");
	const run: AgentRunRecord = {
		id: genId("run"),
		request,
		model: meta?.model ?? null,
		provider: meta?.provider ?? null,
		startedAt: Date.now(),
		endedAt: null,
		status: "open",
		inputTokens: 0,
		outputTokens: 0,
		steps: 0,
		toolCalls: 0,
		taskIds: [],
	};
	runtime.activeRun = run;
	return run;
}

export function endAgentRun(
	status: "completed" | "aborted" | "error",
): AgentRunRecord | null {
	const run = runtime.activeRun;
	if (!run) return null;
	if (runtime.activeTask) {
		endAgentTask(status, {});
	}
	run.status = status;
	run.endedAt = Date.now();
	runtime.runHistory.push(run);
	if (runtime.runHistory.length > MAX_RUN_HISTORY) runtime.runHistory.shift();
	runtime.activeRun = null;
	return run;
}

export function recordAgentStep(usage?: {
	inputTokens?: number;
	outputTokens?: number;
}): void {
	const run = runtime.activeRun;
	const task = runtime.activeTask;
	if (run) {
		run.steps += 1;
		if (usage?.inputTokens) run.inputTokens += usage.inputTokens;
		if (usage?.outputTokens) run.outputTokens += usage.outputTokens;
	}
	if (task && usage) {
		task.inputTokens += usage.inputTokens ?? 0;
		task.outputTokens += usage.outputTokens ?? 0;
	}
}

function syncRunFromTask(task: AgentTaskRecord): void {
	const run = runtime.activeRun;
	if (!run) return;
	run.toolCalls += task.ops.length;
	if (!run.taskIds.includes(task.id)) run.taskIds.push(task.id);
}

export function agentRunHistory(): readonly AgentRunRecord[] {
	return runtime.runHistory;
}

export function getActiveAgentRun(): AgentRunRecord | null {
	return runtime.activeRun;
}

/** Session aggregate for the /usage surface. */
export function agentSessionUsage(): {
	runs: number;
	toolCalls: number;
	inputTokens: number;
	outputTokens: number;
	tasks: number;
} {
	let runs = 0;
	let toolCalls = 0;
	let inputTokens = 0;
	let outputTokens = 0;
	for (const r of runtime.runHistory) {
		runs += 1;
		toolCalls += r.toolCalls;
		inputTokens += r.inputTokens;
		outputTokens += r.outputTokens;
	}
	return {
		runs,
		toolCalls,
		inputTokens,
		outputTokens,
		tasks: runtime.taskHistory.length,
	};
}

// â”€â”€ Tool envelope (the only mutation gateway) â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

const TASK_BOUNDARY_TOOLS = new Set([
	"undo",
	"redo",
	"undo_agent_task",
	"redo_agent_task",
]);

const READ_ONLY_TOOLS = new Set([
	"get_project_summary",
	"get_media_assets",
	"search_clips",
	"get_clip",
	"get_track",
	"get_available_effects",
	"list_markers",
	"list_transitions",
	"get_agent_usage",
	"get_context",
	"get_vision_status",
	"list_skills",
]);

export const TOOL_METADATA: Record<string, AgentToolMetadata> = {
	browser_open: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_close: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: false,
	},
	browser_navigate: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_back: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_forward: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_reload: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_observe: {
		mutatesEditor: false,
		mutatesBrowser: false,
		requiresFreshObservation: true,
	},
	browser_click: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	// Takes a ref, so it requires a fresh observation like every other ref-taking
	// tool. It was `false` before C31, which is the exact shape of the bug: the
	// flag existed and nobody acted on it.
	browser_type: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_press: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: false,
	},
	browser_scroll: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: false,
	},
	browser_wait: {
		mutatesEditor: false,
		mutatesBrowser: false,
		requiresFreshObservation: false,
	},
	browser_take_control: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_resume: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_pause: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: false,
	},
	browser_stop: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: false,
	},
	browser_new_tab: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_switch_tab: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_close_tab: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_authorize_action: {
		mutatesEditor: false,
		mutatesBrowser: false,
		requiresFreshObservation: false,
	},

	// --- v1.2 (C31) ------------------------------------------------------
	//
	// `requiresFreshObservation` was DECLARED on this table and read by nothing,
	// so every `false` above was a claim nobody acted on. It is read in
	// `use-agent-chat.ts` now (C32): a ref-taking tool called with no perceive for
	// the current page state gets a fresh L2 perceive injected first.
	//
	// All eleven ref-taking tools are `true`. That is the whole point of the flag:
	// a ref is only meaningful relative to the model that issued it, and the only
	// way to guarantee a fresh one is to require the observation.
	browser_perceive: {
		mutatesEditor: false,
		mutatesBrowser: false,
		requiresFreshObservation: false,
	},
	browser_double_click: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_hover: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_select: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_check: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_radio: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_set_slider: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_set_date: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_drag: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_upload: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: true,
	},
	browser_keyboard: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: false,
	},
	browser_download: {
		mutatesEditor: false,
		mutatesBrowser: true,
		requiresFreshObservation: false,
	},
	browser_import: {
		mutatesEditor: true,
		mutatesBrowser: false,
		requiresFreshObservation: false,
	},
	browser_add_to_timeline: {
		mutatesEditor: true,
		mutatesBrowser: false,
		requiresFreshObservation: false,
	},
	research_extract: {
		mutatesEditor: false,
		mutatesBrowser: false,
		requiresFreshObservation: false,
	},
};

function toolMetadata(name: string): AgentToolMetadata {
	return (
		TOOL_METADATA[name] ?? {
			mutatesEditor: !READ_ONLY_TOOLS.has(name),
			mutatesBrowser: false,
			requiresFreshObservation: false,
		}
	);
}

/** The machine-readable shape a tool returns when it needs an answer. */
interface NeedsInputResult {
	ok?: boolean;
	needsInput?: boolean;
	kind?: PendingKind;
	missing?: string[];
	question?: string;
	intent?: string;
	resolved?: Record<string, unknown>;
	choices?: string[];
	candidates?: PendingCandidate[];
}

/**
 * INVARIANT E/F: a tool that answers with `needsInput` opens a PendingTask so
 * the NEXT user message resumes this exact task instead of starting a new one.
 * Registration happens here (the single choke point every tool passes
 * through), so no tool can forget it.
 */
function registerPending(
	runId: string | null,
	tool: string,
	result: NeedsInputResult,
): void {
	if (!runId || !result.question || !result.missing?.length) return;
	createPending({
		runId,
		kind: result.kind ?? "clarification",
		tool,
		intent: result.intent ?? tool,
		resolved: result.resolved ?? {},
		missing: result.missing,
		question: result.question,
		...(result.choices ? { choices: result.choices } : {}),
		...(result.candidates ? { candidates: result.candidates } : {}),
	});
}

/**
 * The page state this run last perceived, and the projection of it.
 *
 * Run-scoped rather than global: a ref from a *previous* run is as dead as one
 * from before a navigation, and the whole point is that a ref only means
 * something relative to the observation that produced it.
 */
const perceptionState: {
	pageStateId: string | null;
	level: number;
	runId: string | null;
} = { pageStateId: null, level: 0, runId: null };

/** Forget the run's perception. Called when a run ends. */
export function resetPerceptionForRun(runId: string | null): void {
	if (perceptionState.runId !== runId) {
		perceptionState.pageStateId = null;
		perceptionState.runId = runId;
		perceptionState.level = 0;
	}
}

/**
 * Make sure a fresh L2 perception exists before a ref-taking tool runs.
 *
 * Injected rather than demanded because the alternative is a wave of
 * `STALE_PAGE` errors on first run: the tool schema *requires* `pageStateId`, and
 * a model that has not perceived yet has nothing to put there. Asking it to
 * perceive first is one extra round trip; making it guess is a refusal.
 */
async function ensureFreshPerception(): Promise<void> {
	const runId = runtime.activeRun?.id ?? null;
	resetPerceptionForRun(runId);
	if (perceptionState.pageStateId) return;

	try {
		const model = await browserService.perceive({ level: 2 });
		perceptionState.pageStateId = model.page.stateId;
		perceptionState.level = 2;
	} catch {
		// A failed perceive must not block the action. The action will fail with
		// its own precise code, which is a better outcome than an error here that
		// says nothing about what went wrong.
	}
}

/** Record that a `browser_perceive` tool call produced a model. */
function notePerception(result: unknown): void {
	const value = result as { model?: PageModel } | undefined;
	const model = value?.model;
	const stateId = model?.page?.stateId;
	if (typeof stateId === "string" && stateId) {
		perceptionState.pageStateId = stateId;
		perceptionState.runId = runtime.activeRun?.id ?? null;
		raiseAuthPendingIfBlocked(model);
	}
}

/**
 * Open an `auth` PendingTask when perception hits a wall only a human can clear.
 *
 * ## Why this makes `auth` reachable
 *
 * `PendingKind` declared `auth` from the start and **nothing ever created one** -
 * only tests did. So a page behind a sign-in or a CAPTCHA produced no question,
 * no pending task, and no instruction: the model saw `authState: "required"`,
 * had no tool for it, and either guessed or gave up.
 *
 * The two states are asked about differently, and the difference is the point:
 *
 *   `required`        -> "please sign in"  - the human can type a password.
 *   `captcha_required`-> "please clear the CAPTCHA" - the human must solve a
 *                        challenge, and the model must NOT try. Routing a CAPTCHA
 *                        to "sign in" is the wrong instruction and is
 *                        unfalsifiable from the model's side: it looks exactly
 *                        like a login form.
 *
 * One question per run, so a CAPTCHA seen on every re-perceive does not stack up.
 */
function raiseAuthPendingIfBlocked(model: PageModel | undefined): void {
	const state = model?.authentication?.state;
	if (state !== "required" && state !== "captcha_required") return;
	const runId = runtime.activeRun?.id ?? null;
	// One live question per run; asking twice is noise the model cannot act on.
	if (getPendingForRun(runId)) return;

	const captcha = state === "captcha_required";
	createPending({
		// `PendingTask.runId` is a `string`, and a null here means the runtime has
		// no run open. The question is still worth asking - it is the only way the
		// model learns a human has to act - so it is filed under the empty run id
		// rather than dropped. A dropped question is the exact bug this fixes.
		runId: runId ?? "",
		kind: "auth",
		tool: "browser_perceive",
		intent: captcha ? "captcha_clear" : "sign_in",
		resolved: { pageStateId: model?.page?.stateId ?? "" },
		missing: [],
		question: captcha
			? "This page is behind a CAPTCHA, which I cannot and must not solve. " +
				"Please clear it in the browser window, then tell me to continue."
			: "This page needs you to sign in. Please do that in the browser window, " +
				"then tell me to continue.",
	});
}

/**
 * Project a tool result before it reaches the model's context (C32).
 *
 * Only the two tool families that produce large payloads are touched. Everything
 * else is passed through untouched, because a projection that rewrites results it
 * does not understand is a projection that can lose information.
 */
function projectToolResult(name: string, result: unknown): unknown {
	if (name === "browser_perceive") {
		notePerception(result);
		const value = result as
			| { model?: Parameters<typeof projectPerceive>[0] }
			| undefined;
		if (value?.model) {
			return {
				...(result as Record<string, unknown>),
				...projectPerceive(value.model),
			};
		}
		return result;
	}
	if (name.startsWith("browser_") && name !== "browser_observe") {
		return projectAct(name, result as Record<string, unknown> | undefined);
	}
	return result;
}

// These operations need independent fenced ownership. The current task
// envelope holds a legacy batch across awaits, so it cannot safely invoke
// them until task-level isolation and history are qualified.
const TASK_OWNERSHIP_GATED_TOOLS = new Set(["remove_silence", "trim_clip"]);

/**
 * Wrap a ToolSet so every execute() is tracked by the active task. The first
 * mutating tool opens the engine batch; task end commits it as one undo entry.
 */ export function withAgentTaskEnvelope<T extends ToolSet>(
	tools: T,
	meta?: { model?: string | null; provider?: string | null },
): T {
	const wrapped: Record<string, unknown> = {};
	for (const [name, t] of Object.entries(tools)) {
		const tool = t as { execute?: (...args: unknown[]) => unknown };
		if (typeof tool?.execute !== "function") {
			wrapped[name] = t;
			continue;
		}
		wrapped[name] = {
			...tool,
			execute: async (...args: unknown[]) => {
				if (TASK_OWNERSHIP_GATED_TOOLS.has(name)) {
					return {
						ok: false, verified: false,
						error: "This operation is unavailable until agent task ownership is qualified. Use the timeline controls.",
					} as never;
				}
				const metadata = toolMetadata(name);
				const isBoundary = TASK_BOUNDARY_TOOLS.has(name);
				if (isBoundary && runtime.activeTask) {
					endAgentTask("completed");
				}
				await pendingTaskClose;
				if (taskHistoryBusy) throw new Error("Agent history operation in progress");
				if (!runtime.activeTask) {
					// The run id is read LIVE, not from the memo-time `meta`: the
					// envelope is built once per connection, long before any run
					// exists, so a captured runId would always be null and a
					// PendingTask could never be attached to its run.
					beginAgentTask("Agent edit", {
						...meta,
						runId: runtime.activeRun?.id ?? null,
					});
				}
				const task = runtime.activeTask;
				if (!task) throw new Error("agent-tasks: failed to open a task");
				// INVARIANT J: a mutating tool may open the batch BEFORE it knows
				// whether it will actually mutate (the precondition check lives
				// inside execute). If the tool comes back with needsInput, the
				// batch is CANCELLED so the question the agent asks leaves zero
				// undo entries â€” asking must never be undoable.
				const openedBatch = metadata.mutatesEditor && !runtime.batchOpen;
				if (openedBatch) {
					engineStore.beginBatch();
					runtime.batchOpen = true;
					runtime.editorMutated = true;
					taskStartFence = await nativeContentRouter.getProjectFence?.() ?? null;
					// AX-6: group the task's native dispatches into ONE Rust
					// history entry, so one editor Undo reverts the task.
          if (isNativeShell()) {
            taskScopeId = await nativeContentRouter.beginEditScope();
            if (!taskScopeId) {
              runtime.batchOpen = false;
              engineStore.cancelBatch();
              throw new Error("Native edit scope unavailable");
            }
            setAgentEditScope(taskScopeId);
          }
				}
				try {
					// C34: the browser activity feed is driven from HERE, not from
					// the panel's own click handlers.
					//
					// The old feed logged what the *user* clicked in the panel and
					// was silent about everything the agent did on its own â€” which
					// is most of what it does. This is the one place that sees
					// every tool call the agent makes.
					const phrase = phraseFor(name);
					if (phrase) {
						pushActivity(
							"agent",
							phrase === "Reading the page" ? phrase : phrase,
						);
					}
					// C32: `requiresFreshObservation` is READ here. It was
					// declared on this table and read by nothing, so every value on
					// it - including the eleven `true`s added in C31 - was a claim
					// nobody acted on.
					//
					// A ref is only meaningful relative to the model that issued
					// it. If this run has not perceived the current page state, a
					// ref-taking tool has nothing valid to act on, so a fresh L2
					// perceive is injected first.
					if (metadata.requiresFreshObservation) {
						await ensureFreshPerception();
					}
					const raw = await (
						tool.execute as (a: unknown, b: unknown) => unknown
					)(args[0], args[1]);
					const result = raw as NeedsInputResult | undefined;
					// AX-1: tools fire-and-forget dispatchEditorCommand and then
					// hardcode ok/verified. Drain the faÃ§ade-tracked native
					// legs now and override the claim when any declined or
					// failed â€” the model must never report "Done âœ“" for an
					// edit Rust refused. (Off-shell drain is trivially true.)
					const nativeConfirmed = await drainPendingNativeDispatches();
					if (openedBatch && result?.needsInput === true) {
						// Nothing was mutated: discard the batch entirely.
						engineStore.cancelBatch();
            if (taskScopeId) await nativeContentRouter.finishEditScope(taskScopeId, false);
            taskScopeId = null;
            setAgentEditScope();
						runtime.batchOpen = false;
						runtime.editorMutated = false;
						task.ops.push({ tool: name, ok: true, at: Date.now() });
						registerPending(task.runId, name, result);
						return result as never;
					}
					const confirmedResult =
						nativeConfirmed || result == null || typeof result !== "object"
							? result
							: {
									...result,
									ok: false,
									verified: false,
									error: `Native store did not confirm this edit (${name}); it was declined or failed to apply. Do not report it as done â€” re-read the project state before retrying.`,
								};
					const ok = confirmedResult?.ok !== false;
					task.ops.push({ tool: name, ok, at: Date.now() });
					// The recycling milestone: a reused tab changing sites with no
					// explanation reads as the agent wandering off. The expand
					// report names the retired domain, so the feed can say what
					// happened while the intent is still known.
					if (
						name === "browser_research_expand" &&
						typeof confirmedResult === "object" &&
						confirmedResult !== null
					) {
						const report = (confirmedResult as unknown as { report?: unknown }).report as
							| {
									tab_id?: unknown;
									opened_domain?: unknown;
									recycled_from_domain?: unknown;
							  }
							| undefined;
						if (
							typeof report?.recycled_from_domain === "string" &&
							report.recycled_from_domain.length > 0
						) {
							const tab =
								typeof report.tab_id === "string" && report.tab_id.length > 0
									? report.tab_id
									: "tab-?";
							const next =
								typeof report.opened_domain === "string" &&
								report.opened_domain.length > 0
									? report.opened_domain
									: "the next source";
							pushActivity(
								"agent",
								recycledTabMessage(tab, report.recycled_from_domain, next),
							);
						}
					}
					// C32: projection. A `browser_perceive` returns 200 elements
					// and an action returns a whole observation; neither belongs in
					// the model's context verbatim on every turn.
					return projectToolResult(name, confirmedResult) as never;
				} catch (err) {
					task.ops.push({ tool: name, ok: false, at: Date.now() });
					throw err;
				}
			},
		};
	}
	return wrapped as T;
}
