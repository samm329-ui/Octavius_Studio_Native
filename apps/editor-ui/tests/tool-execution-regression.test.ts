/**
 * tool-execution-regression.test.ts
 *
 * The bug this pins shut: the model reasoned correctly ("I'll search for
 * Kolkata skyline footage…"), the gateway received dozens of `tool_call_delta`
 * events, `finish_reason` was `tool_calls` — and NO tool ever ran. The run
 * closed at step 1 with `tool_calls=0` and the UI reported
 * "No media search run found."
 *
 * Cause: `doStream` emitted only `tool-input-start` / `-delta` / `-end`, which
 * the SDK treats as progressive DISPLAY parts. Tool execution switches on
 * `case 'tool-call'` in `ai/generate-text/execute-tools-from-stream.ts` and
 * nothing else, so a stream without a `tool-call` part can never run a tool.
 *
 * These drive the real `createGatewayModel` through the real AI SDK
 * `streamText`, with a stubbed transport — no key, no Tauri.
 *
 * RUN: node --import tsx --test tests/tool-execution-regression.test.ts
 */
import assert from "node:assert/strict";
import { test } from "node:test";
import type { LanguageModelV3 } from "@ai-sdk/provider";
import { type ToolSet, stepCountIs, streamText, tool } from "ai";
import { z } from "zod";
import type {
	GatewayEvent,
	GatewayTransport,
} from "../src/features/editor/ai/gateway/gateway-client";
import {
	createGatewayModel,
	serializeToolArguments,
	translatePrompt,
} from "../src/features/editor/ai/gateway/gateway-model";

/**
 * A transport that delivers events on a LATER tick, the way real Tauri IPC
 * does. Delivering synchronously inside `registerChannel` resolves the whole
 * stream before the SDK attaches its reader, which loses every chunk.
 */
function makeStub(events: GatewayEvent[]): GatewayTransport {
	return {
		invoke<T>(): Promise<T> | null {
			return Promise.resolve(undefined as T);
		},
		registerChannel(onEvent: (event: GatewayEvent) => void) {
			queueMicrotask(() => {
				for (const event of events) onEvent(event);
			});
			return { id: 1, dispose: () => {} };
		},
	};
}

function makeModel(transport: GatewayTransport): LanguageModelV3 {
	return createGatewayModel({
		providerId: "openrouter",
		model: "test/model",
		baseUrl: "https://example.invalid/v1",
		transport,
	});
}

/** Runs one stream to completion and returns the observed fullStream parts. */
async function run(
	events: GatewayEvent[],
	tools: ToolSet,
) {
	const model = makeModel(makeStub(events));
	const result = streamText({
		model,
		prompt: "find a Kolkata skyline clip",
		tools,
	});
	const parts: Array<Record<string, unknown>> = [];
	for await (const part of result.fullStream) {
		parts.push(part as unknown as Record<string, unknown>);
	}
	return { parts, result };
}

/**
 * Reads the RAW V3 parts the model emits, before the SDK parses them.
 * `fullStream` hands back already-parsed inputs, so the raw-string contract
 * can only be observed here.
 */
async function v3Parts(events: GatewayEvent[]) {
	const model = makeModel(makeStub(events));
	const res = (await model.doStream({
		prompt: [{ role: "user", content: [{ type: "text", text: "go" }] }],
	} as never)) as { stream: ReadableStream<Record<string, unknown>> };
	const parts: Array<Record<string, unknown>> = [];
	for await (const part of res.stream) parts.push(part);
	return parts;
}

const toolCallEvents = (args: string[]): GatewayEvent[] => [
	{
		type: "tool_call_delta",
		index: 0,
		id: "call_abc",
		name: "search_media",
		arguments: "",
	},
	...args.map(
		(a): GatewayEvent => ({
			type: "tool_call_delta",
			index: 0,
			arguments: a,
		}),
	),
	{ type: "done", finish_reason: "tool_calls" },
];

test("TOOL-EXEC: the tool ACTUALLY runs when the provider asks for it", async () => {
	let executedWith: unknown = null;
	const search = tool({
		description: "Search stock footage.",
		inputSchema: z.object({ query: z.string() }),
		execute: async (input: { query: string }) => {
			executedWith = input;
			return { ok: true };
		},
	});

	const { parts } = await run(
		toolCallEvents(['{"que', 'ry":"Kolkata skyline"}']),
		{ search_media: search },
	);

	// THE assertion that failed before the fix.
	assert.notEqual(
		executedWith,
		null,
		"the tool never executed — no `tool-call` part reached the SDK",
	);
	assert.deepEqual(executedWith, { query: "Kolkata skyline" });
	assert.ok(
		parts.some((p) => p.type === "tool-result"),
		"the loop must continue past the tool and produce a tool-result",
	);
});

test("TOOL-EXEC: arguments split across many deltas are reassembled", async () => {
	// The real provider streamed the same call across 44 separate deltas.
	let got: unknown = null;
	const search = tool({
		description: "Search stock footage.",
		inputSchema: z.object({ query: z.string() }),
		execute: async (i: { query: string }) => {
			got = i.query;
			return "ok";
		},
	});

	const chunks = [
		'{"que',
		'ry":"Kolk',
		"ata sk",
		"yline from",
		" Howrah",
		' Bridge"}',
	];
	// Guard the fixture itself: a typo here would assert that the accumulator
	// silently corrupts arguments, which is the opposite of what it must do.
	assert.equal(
		chunks.join(""),
		'{"query":"Kolkata skyline from Howrah Bridge"}',
	);
	await run(toolCallEvents(chunks), { search_media: search });
	assert.equal(got, "Kolkata skyline from Howrah Bridge");
});

test("TOOL-EXEC: the model emits a tool-call part with the RAW json string", async () => {
	// The SDK calls `.trim()` on `input` and routes it through safeParseJSON, so
	// a pre-parsed object would throw. Pin the raw-string contract at the V3
	// layer — `fullStream` reports the SDK's already-parsed input.
	const parts = await v3Parts(toolCallEvents(['{"query":"howrah"}']));
	const call = parts.find((p) => p.type === "tool-call");

	assert.ok(call, "a tool-call part must be emitted");
	assert.equal(call.toolCallId, "call_abc");
	assert.equal(call.toolName, "search_media");
	assert.equal(
		typeof call.input,
		"string",
		"input must be the raw JSON string",
	);
	assert.equal(call.input, '{"query":"howrah"}');
});

test("TOOL-EXEC: parallel tool calls each get their own tool-call part", async () => {
	const seen: string[] = [];
	const a = tool({
		description: "a",
		inputSchema: z.object({ n: z.number() }),
		execute: async (i: { n: number }) => {
			seen.push(`a${i.n}`);
			return "a-done";
		},
	});
	const b = tool({
		description: "b",
		inputSchema: z.object({ n: z.number() }),
		execute: async (i: { n: number }) => {
			seen.push(`b${i.n}`);
			return "b-done";
		},
	});

	const { parts } = await run(
		[
			{
				type: "tool_call_delta",
				index: 0,
				id: "c0",
				name: "a",
				arguments: '{"n":1}',
			},
			{
				type: "tool_call_delta",
				index: 1,
				id: "c1",
				name: "b",
				arguments: '{"n":2}',
			},
			{ type: "done", finish_reason: "tool_calls" },
		],
		{ a, b },
	);

	const calls = parts.filter((p) => p.type === "tool-call");
	assert.equal(calls.length, 2, "both tool calls must be emitted");
	assert.deepEqual(seen.sort(), ["a1", "b2"]);
});

test("TOOL-EXEC: a no-argument tool still executes (empty input means {})", async () => {
	// Providers frequently send a completely empty argument string.
	let ran = false;
	const noop = tool({
		description: "no args",
		inputSchema: z.object({}),
		execute: async () => {
			ran = true;
			return "ok";
		},
	});

	await run(
		[
			{
				type: "tool_call_delta",
				index: 0,
				id: "c0",
				name: "noop",
				arguments: "",
			},
			{ type: "done", finish_reason: "tool_calls" },
		],
		{ noop },
	);
	assert.equal(ran, true, "an empty argument string is a valid no-arg call");
});

test("TOOL-EXEC: a failed stream closes tool display parts but executes nothing", async () => {
	let ran = false;
	const guard = tool({
		description: "must not run",
		inputSchema: z.object({ q: z.string() }),
		execute: async () => {
			ran = true;
			return "ok";
		},
	});

	// Arguments are deliberately truncated mid-JSON, then the provider fails.
	// Executing a half-parsed call would be worse than not running it at all.
	const { parts } = await run(
		[
			{
				type: "tool_call_delta",
				index: 0,
				id: "c0",
				name: "guard",
				arguments: '{"q":"unfinis',
			},
			{
				type: "error",
				message: "AI_PROVIDER: upstream died",
				code: "AI_PROVIDER",
			},
		],
		{ guard },
	);

	assert.equal(ran, false, "a truncated tool call must never execute");
	assert.equal(
		parts.filter((p) => p.type === "tool-call").length,
		0,
		"no tool-call part may be emitted on the error path",
	);
	assert.ok(
		parts.some((p) => p.type === "tool-input-end"),
		"the display stream must still be closed cleanly",
	);
});

test("WIRE: a reasoning-only step reports an error instead of silence", async () => {
	// Observed in the live trace: `finish_reason=stop saw_text=false
	// saw_tool=false saw_reasoning=true`, 156 reasoning events, zero text, zero
	// tool calls. The old guard counted ANY reasoning as progress, so the step
	// "succeeded", the user saw only a Reasoning block, and the loop burned
	// steps 1→9 (~40s) re-deriving the same plan before ending in silence.
	const parts = await v3Parts([
		{ type: "reasoning", delta: "I should open the browser..." },
		{ type: "reasoning", delta: " but there is nothing to act on." },
		{ type: "done", finish_reason: "stop" },
	]);

	const error = parts.find((p) => p.type === "error") as
		| { error?: { message?: string } }
		| undefined;
	assert.ok(error, "a reasoning-only step must NOT be reported as success");
	assert.match(
		error?.error?.message ?? "",
		/AI_REASONING_ONLY/,
		"the error must name the reasoning-only cause distinctly",
	);
	assert.ok(
		!parts.some((p) => p.type === "finish"),
		"no successful finish may be emitted for an answerless step",
	);
});

test("WIRE: a reasoning + text step is still a success", async () => {
	// The guard must only fire when there is genuinely NO answer. Reasoning
	// followed by real text is a normal completion.
	const parts = await v3Parts([
		{ type: "reasoning", delta: "thinking" },
		{ type: "text_delta", delta: "Here is the answer." },
		{ type: "done", finish_reason: "stop" },
	]);
	assert.ok(
		parts.some((p) => p.type === "finish"),
		"reasoning + text must still finish successfully",
	);
	assert.ok(!parts.some((p) => p.type === "error"));
});

test("WIRE: a tool call with reasoning and no text is still a success", async () => {
	// A tool call is progress even with no prose — this must not regress into
	// the reasoning-only error.
	const parts = await v3Parts(toolCallEvents(['{"query":"kolkata"}']));
	assert.ok(
		parts.some((p) => p.type === "finish"),
		"a tool call must finish successfully",
	);
	assert.ok(!parts.some((p) => p.type === "error"));
});

test("WIRE: a fully empty step still reports AI_EMPTY_RESPONSE", async () => {
	const parts = await v3Parts([{ type: "done", finish_reason: "stop" }]);
	const error = parts.find((p) => p.type === "error") as
		| { error?: { message?: string } }
		| undefined;
	assert.match(
		error?.error?.message ?? "",
		/AI_EMPTY_RESPONSE/,
		"a step with no reasoning at all keeps the original code",
	);
});

test("TOOL-EXEC: a synchronous transport cannot lose its first event", async () => {
	// Regression for the temporal-dead-zone `channel?.id` read inside the
	// registerChannel callback: it threw BEFORE the try/catch, so the event was
	// dropped and a stream that HAD content reported AI_EMPTY_RESPONSE.
	let disposed = 0;
	const synchronous: GatewayTransport = {
		invoke<T>(): Promise<T> | null {
			return Promise.resolve(undefined as T);
		},
		registerChannel(onEvent: (event: GatewayEvent) => void) {
			onEvent({
				type: "tool_call_delta",
				index: 0,
				id: "c0",
				name: "noop",
				arguments: '{"n":1}',
			});
			onEvent({ type: "done", finish_reason: "tool_calls" });
			return { id: 7, dispose: () => { disposed++; } };
		},
	};

	const noop = tool({
		description: "no args",
		inputSchema: z.object({ n: z.number() }),
		execute: async () => "ok",
	});

	const model = makeModel(synchronous);
	const parts: Array<Record<string, unknown>> = [];
	// Read directly off doStream: a synchronous transport resolves before the
	// SDK's reader attaches, so this is the only way to observe the parts.
	const res = (await model.doStream({
		prompt: [{ role: "user", content: [{ type: "text", text: "go" }] }],
	} as never)) as { stream: ReadableStream<Record<string, unknown>> };
	for await (const part of res.stream) parts.push(part);

	assert.ok(
		parts.some((p) => p.type === "tool-input-start"),
		"the first event was dropped",
	);
	assert.ok(parts.some((p) => p.type === "tool-call"));
	assert.ok(
		!parts.some((p) => p.type === "error"),
		"a stream with content must not report an error",
	);
	assert.equal(disposed, 1, "a synchronous terminal event releases its channel");
});

test("WIRE: replayed tool_calls carry arguments as a JSON STRING, not an object", () => {
	// The second and later steps replay the assistant message. By then the SDK
	// has parsed `input` into an object, and OpenRouter rejects the object form
	// of `tool_calls[].function.arguments` with HTTP 400 — which is exactly what
	// happened: step 1 worked, step 2 was "Provider error (HTTP 400)".
	const { messages } = translatePrompt([
		{
			role: "assistant",
			content: [
				{ type: "text", text: "Reading project" },
				{
					type: "tool-call",
					toolCallId: "c1",
					toolName: "get_project_summary",
					input: { includeClips: true },
				} as never,
			],
		},
	]);

	const assistant = messages[0] as unknown as {
		tool_calls?: Array<{ function: { arguments: unknown } }>;
	};
	const args = assistant.tool_calls?.[0]?.function.arguments;
	assert.equal(typeof args, "string", "arguments must be a JSON string");
	assert.equal(args, '{"includeClips":true}');
});

test("WIRE: an already-string input passes through untouched", () => {
	// Providers sometimes replay the raw string; do not double-encode it.
	const { messages } = translatePrompt([
		{
			role: "assistant",
			content: [
				{
					type: "tool-call",
					toolCallId: "c1",
					toolName: "trim_clip",
					input: '{"clipId":"a"}',
				} as never,
			],
		},
	]);
	const assistant = messages[0] as unknown as {
		tool_calls?: Array<{ function: { arguments: unknown } }>;
	};
	assert.equal(assistant.tool_calls?.[0]?.function.arguments, '{"clipId":"a"}');
});

test("WIRE: serializeToolArguments never throws on hostile input", () => {
	assert.equal(serializeToolArguments("raw"), "raw");
	assert.equal(serializeToolArguments({ a: 1 }), '{"a":1}');
	assert.equal(serializeToolArguments(null), "{}");
	assert.equal(serializeToolArguments(undefined), "{}");
	// Circular: must degrade, not explode mid-request.
	const circular: Record<string, unknown> = {};
	circular.self = circular;
	assert.equal(serializeToolArguments(circular), "{}");
});

test("WIRE: a full two-step tool round trip replays a valid assistant message", async () => {
	// End-to-end shape of the real failure: step 1 emits a tool call, the tool
	// runs, and step 2's request must carry the assistant tool_calls plus the
	// tool result with a matching tool_call_id.
	const seen: Array<Record<string, unknown>> = [];
	let call = 0;

	const model = createGatewayModel({
		providerId: "openrouter",
		model: "test/model",
		baseUrl: "https://example.invalid/v1",
		transport: {
			invoke<T>(
				command: string,
				args?: Record<string, unknown>,
			): Promise<T> | null {
				if (command === "octavius_ai_stream") {
					seen.push(args?.request as Record<string, unknown>);
				}
				return Promise.resolve(undefined as T);
			},
			registerChannel(onEvent: (event: GatewayEvent) => void) {
				queueMicrotask(() => {
					if (call++ === 0) {
						onEvent({
							type: "tool_call_delta",
							index: 0,
							id: "c1",
							name: "search_media",
							arguments: '{"query":"kolkata"}',
						} as GatewayEvent);
						onEvent({
							type: "done",
							finish_reason: "tool_calls",
						} as GatewayEvent);
					} else {
						onEvent({
							type: "text_delta",
							delta: "Found 3 clips.",
						} as GatewayEvent);
						onEvent({ type: "done", finish_reason: "stop" } as GatewayEvent);
					}
				});
				return { id: 1, dispose: () => {} };
			},
		},
	});

	const search = tool({
		description: "Search stock footage.",
		inputSchema: z.object({ query: z.string() }),
		execute: async () => ({ ok: true, results: 3 }),
	});

	const result = streamText({
		model,
		prompt: "find a Kolkata clip",
		tools: { search_media: search },
		stopWhen: stepCountIs(3),
	});
	for await (const _ of result.fullStream) {
		// drain
	}

	assert.ok(seen.length >= 2, `expected >=2 requests, saw ${seen.length}`);
	// The SECOND request is the one that 400'd.
	const second = seen[1].messages as Array<Record<string, unknown>>;
	const assistant = second.find((m) => m.role === "assistant");
	const toolMsg = second.find((m) => m.role === "tool");

	assert.ok(assistant, "step 2 must replay the assistant message");
	const toolCalls = assistant.tool_calls as Array<{
		id: string;
		function: { name: string; arguments: unknown };
	}>;
	assert.equal(toolCalls[0].id, "c1");
	assert.equal(
		typeof toolCalls[0].function.arguments,
		"string",
		"replayed arguments must be a JSON string",
	);
	assert.equal(toolCalls[0].function.arguments, '{"query":"kolkata"}');

	assert.ok(toolMsg, "step 2 must carry the tool result");
	assert.equal(toolMsg.tool_call_id, "c1", "tool_call_id must match the call");
});
