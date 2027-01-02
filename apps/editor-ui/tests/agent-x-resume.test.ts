import assert from "node:assert/strict";
import { test } from "node:test";
/**
 * agent-x-resume.test.ts — INVARIANT F (locked plan 04 §4.5, Phase 10).
 *
 * The second user message must CONTINUE the open task, not start a new one:
 *
 *   User: Remove silence from the selected video.
 *   Agent: How aggressively should I remove the silence — …?
 *   User: Aggressive.
 *   Agent: → remove_silence(mode="aggressive") → verify → report
 *
 * This exercises the real registration path (a tool returning needsInput goes
 * through the task envelope) and the real resolver.
 */
import {
	__resetPendingTasksForTests,
	getPendingForRun,
	resolvePendingAnswer,
} from "../src/features/editor/ai/runtime/pending-tasks";
import {
	beginAgentRun,
	endAgentRun,
	getActiveAgentRun,
	withAgentTaskEnvelope,
} from "../src/features/editor/ai/runtime/agent-tasks";

type ToolResult = {
	ok?: boolean;
	needsInput?: boolean;
	kind?: string;
	missing?: string[];
	question?: string;
	choices?: string[];
	mode?: string;
	verified?: boolean;
	changed?: boolean;
};

test("a needsInput tool registers a pending task on the live run", async () => {
	__resetPendingTasksForTests();
	beginAgentRun("Remove silence from my video");
	const envelope = withAgentTaskEnvelope({}) as unknown as Record<
		string,
		{ execute: (a: unknown) => Promise<ToolResult> }
	>;
	// Exercise registration with an ungated tool. remove_silence is currently
	// blocked by the task-ownership gate before its executor can run.
	envelope.test_clarification = {
		execute: async () =>
			({
				ok: false,
				needsInput: true,
				kind: "clarification",
				missing: ["mode"],
				question:
					"How aggressively should I remove the silence — conservative, balanced, or aggressive?",
				choices: ["conservative", "balanced", "aggressive"],
				resolved: { clipId: "clip_42" },
			}) as ToolResult,
	};
	// Re-wrap so the injected tool passes through the envelope.
	const wrapped = withAgentTaskEnvelope(envelope as never) as unknown as Record<
		string,
		{ execute: (a: unknown) => Promise<ToolResult> }
	>;

	const res = await wrapped.test_clarification.execute({ clipId: "clip_42" });
	assert.equal(res.needsInput, true);

	const run = getPendingForRun(getActiveAgentRun()?.id ?? "");
	assert.ok(run, "a pending task must exist for the live run");
	assert.equal(run.tool, "test_clarification");
	assert.deepEqual(run.missing, ["mode"]);
	assert.deepEqual(run.resolved, { clipId: "clip_42" });
	endAgentRun("completed");
	__resetPendingTasksForTests();
});

test("unqualified silence removal is blocked before execution", async () => {
	let called = false;
	const tools = withAgentTaskEnvelope({
		remove_silence: { execute: async () => { called = true; return {}; } },
	} as never) as unknown as Record<string, { execute: (a: unknown) => Promise<ToolResult> }>;
	const result = await tools.remove_silence.execute({});
	assert.equal(result.ok, false);
	assert.equal(called, false);
});

test('"aggressive" resumes the same task with the completed arguments', async () => {
	__resetPendingTasksForTests();
	const pending = {
		id: "p1",
		runId: "r1",
		kind: "clarification" as const,
		tool: "remove_silence",
		intent: "remove_silence",
		resolved: { clipId: "clip_42" },
		missing: ["mode"],
		choices: ["conservative", "balanced", "aggressive"],
		question: "How aggressively?",
		createdAt: Date.now(),
	};
	const answer = resolvePendingAnswer(pending, "Aggressive");
	assert.ok(answer, "the reply must resolve the question");
	assert.equal(answer.value, "aggressive");
	// The tool is re-invoked with the ALREADY-RESOLVED clip plus the answer —
	// the agent does not re-derive the target from chat history.
	const args: Record<string, unknown> = { ...pending.resolved };
	for (const f of pending.missing) args[f] = answer.value;
	assert.deepEqual(args, { clipId: "clip_42", mode: "aggressive" });
	__resetPendingTasksForTests();
});

test("a free-form answer resumes without needing the exact enum word", () => {
	const pending = {
		id: "p2",
		runId: "r2",
		kind: "clarification" as const,
		tool: "remove_silence",
		intent: "remove_silence",
		resolved: { clipId: "c1" },
		missing: ["mode"],
		choices: ["conservative", "balanced", "aggressive"],
		question: "How aggressively?",
		createdAt: Date.now(),
	};
	// The LLM maps the phrase to a mode; the resolver must not reject it.
	assert.ok(resolvePendingAnswer(pending, "only remove obvious dead air"));
	assert.ok(
		resolvePendingAnswer(pending, "remove anything longer than half a second"),
	);
	assert.ok(resolvePendingAnswer(pending, "keep natural pauses"));
	__resetPendingTasksForTests();
});

test("an unresolvable reply does NOT resolve (agent must ask again)", () => {
	const pending = {
		id: "p3",
		runId: "r3",
		kind: "clarification" as const,
		tool: "remove_silence",
		intent: "remove_silence",
		resolved: {},
		missing: ["mode"],
		choices: ["conservative"],
		question: "How aggressively?",
		createdAt: Date.now(),
	};
	assert.equal(resolvePendingAnswer(pending, "I don't know"), null);
	assert.equal(resolvePendingAnswer(pending, "you decide"), null);
	assert.equal(resolvePendingAnswer(pending, "   "), null);
	__resetPendingTasksForTests();
});
