/**
 * gateway-model.ts — `LanguageModelV3` backed by the Rust AI Gateway.
 *
 * Agent X (ToolLoopAgent) believes it talks to a model directly. In reality
 * every call is translated here from AI-SDK V3 semantics to an
 * OpenAI-compatible body, forwarded verbatim by Rust (which attaches the
 * vault credential), and translated back. Provider quirks stay in
 * Rust `providers.rs`; this file owns *only* AI-SDK semantics.
 *
 * Shapes verified against the installed `ai@7.0.83` /
 * `@ai-sdk/provider@4.0.8` `.d.ts` — not from memory. If the SDK is
 * upgraded, the compiler (not runtime) reports drift, because every V3 type
 * below is imported, never redeclared.
 */
import type {
	LanguageModelV3,
	LanguageModelV3CallOptions,
	LanguageModelV3Content,
	LanguageModelV3FinishReason,
	LanguageModelV3GenerateResult,
	LanguageModelV3Prompt,
	LanguageModelV3StreamPart,
	LanguageModelV3Usage,
	SharedV3Warning,
} from "@ai-sdk/provider";
import { getRunTelemetry } from "../runtime/agent-run";
import { aiTrace, kv } from "../runtime/ai-trace";
import { setToolSupport } from "../runtime/model-capabilities";
import {
	type GatewayEvent,
	type GatewayLlmResponse,
	type GatewayTransport,
	gatewayGenerate,
	gatewayStream,
	nativeTransport,
} from "./gateway-client";

export interface GatewayModelConfig {
	providerId: string;
	model: string;
	baseUrl?: string;
	headers?: Record<string, string>;
	transport?: GatewayTransport;
}

/** Fired on the global scope when a stream is silent past the first-token budget. */
export const AI_SLOW_EVENT = "octavius:ai-slow";

/** Budgets are module-level (not per-call) so tests can shrink them. */
export let gatewayFirstTokenMs = 45_000;
export let gatewayHardCapMs = 180_000;

/** Test-only budget override (ES module bindings are read-only to importers). */
export function __setGatewayBudgetsForTests(firstMs: number, capMs: number) {
	gatewayFirstTokenMs = firstMs;
	gatewayHardCapMs = capMs;
}

/**
 * Structured AgentError contract (P0-A FRONTEND half).
 *
 * Rust emits `{ type:"error", message, code, status?, retry_after_secs? }`
 * on the channel; this interface is what the panel reads. `toAgentError`
 * parses any thrown value (Error with `cause`, plain message with an AI_*
 * prefix, or a GatewayEvent error object) into this shape. Category comes
 * from the `code` ONLY — HTTP 502/500 never imply rate-limit.
 */
export type AgentErrorCategory =
	| "auth"
	| "ratelimit"
	| "model"
	| "network"
	| "configuration"
	| "empty"
	| "provider"
	| "cancelled";

export interface AgentError {
	category: AgentErrorCategory;
	code: string;
	message: string;
	retryable: boolean;
	provider?: string;
	model?: string;
	status?: number | null;
	retryAfter?: number | null;
}

function readProp(obj: unknown, names: string[]): unknown {
	if (obj === null || typeof obj !== "object") return undefined;
	const rec = obj as Record<string, unknown>;
	for (const name of names) {
		const value = rec[name];
		if (value !== undefined) return value;
	}
	return undefined;
}

function asFiniteNonNegativeNumber(value: unknown): number | null {
	if (typeof value === "number" && Number.isFinite(value) && value >= 0) {
		return value;
	}
	if (typeof value === "string" && value.trim().length > 0) {
		const parsed = Number(value.trim());
		if (Number.isFinite(parsed) && parsed >= 0) return parsed;
	}
	return null;
}

function codeToCategory(code: string): AgentErrorCategory {
	const c = code.trim().toUpperCase();
	if (c === "AI_AUTH" || c.startsWith("AI_AUTH_")) return "auth";
	if (
		c === "AI_RATELIMIT" ||
		c === "AI_RATE_LIMIT" ||
		c.startsWith("AI_RATELIMIT_") ||
		c.startsWith("AI_RATE_LIMIT_")
	)
		return "ratelimit";
	if (c === "AI_MODEL" || c.startsWith("AI_MODEL_")) return "model";
	if (
		c === "AI_TIMEOUT" ||
		c.startsWith("AI_TIMEOUT_") ||
		c === "AI_PROVIDER_TIMEOUT" ||
		c.startsWith("AI_PROVIDER_TIMEOUT_") ||
		c === "AI_EMPTY_STREAM" ||
		c.startsWith("AI_EMPTY_STREAM_")
	)
		return "network";
	if (
		c === "AI_CONFIGURATION" ||
		c.startsWith("AI_CONFIGURATION_") ||
		c.startsWith("AI_BASE_URL_") ||
		c === "AI_PROVIDER_CREDENTIAL_REQUIRED" ||
		c === "AI_NOT_CONFIGURED"
	)
		return "configuration";
	if (c === "AI_EMPTY_RESPONSE" || c.startsWith("AI_EMPTY_RESPONSE_"))
		return "empty";
	if (c === "AI_CANCELLED" || c === "AI_ABORTED" || c.startsWith("AI_CANCEL"))
		return "cancelled";
	return "provider";
}

function isCancelledMessage(message: string): boolean {
	return /aborted|AbortError|signal is aborted|AI_CANCELLED/i.test(message);
}

/** Parse any thrown/returned error value into the structured AgentError. */
export function toAgentError(err: unknown): AgentError {
	let message: string;
	if (err instanceof Error) {
		message = err.message || String(err);
	} else if (
		err !== null &&
		typeof err === "object" &&
		"message" in err &&
		typeof (err as { message?: unknown }).message === "string"
	) {
		message = (err as { message: string }).message;
	} else {
		message = String(err ?? "Unknown error");
	}

	// Structured fields may live on the error itself, on `cause`, or on a
	// GatewayEvent error object passed directly.
	const directCause = readProp(err, ["cause"]);
	const causes: unknown[] = [err, directCause];
	// Unwrap one nested cause level (Error cause chains are one deep here).
	const nested = readProp(directCause, ["cause"]);
	if (nested !== undefined) causes.push(nested);

	let code: string | null = null;
	let status: number | null = null;
	let retryAfter: number | null = null;
	let provider: string | undefined;
	let model: string | undefined;
	for (const source of causes) {
		if (code === null) {
			const rawCode = readProp(source, ["code", "error_code", "errorCode"]);
			if (
				typeof rawCode === "string" &&
				/^AI_[A-Z0-9_]+$/i.test(rawCode.trim())
			) {
				code = rawCode.trim().toUpperCase();
			}
		}
		if (status === null) {
			const rawStatus = readProp(source, [
				"status",
				"status_code",
				"statusCode",
			]);
			if (typeof rawStatus === "number" && Number.isFinite(rawStatus)) {
				status = rawStatus;
			}
		}
		if (retryAfter === null) {
			const rawRetry = readProp(source, [
				"retryAfter",
				"retry_after_secs",
				"retryAfterSecs",
				"retry_after",
			]);
			const parsed = asFiniteNonNegativeNumber(rawRetry);
			if (parsed !== null) retryAfter = parsed;
		}
		if (provider === undefined) {
			const rawProvider = readProp(source, ["provider", "providerId"]);
			if (typeof rawProvider === "string" && rawProvider.length > 0) {
				provider = rawProvider;
			}
		}
		if (model === undefined) {
			const rawModel = readProp(source, ["model", "modelId"]);
			if (typeof rawModel === "string" && rawModel.length > 0) {
				model = rawModel;
			}
		}
	}

	if (code === null) {
		const prefix = /^\s*(AI_[A-Z0-9_]+)\s*:/.exec(message);
		if (prefix?.[1]) {
			code = prefix[1].toUpperCase();
		} else {
			const anywhere = /\b(AI_[A-Z0-9_]{2,})\b/.exec(message);
			code = anywhere?.[1]?.toUpperCase() ?? "AI_PROVIDER";
		}
	}

	let category = codeToCategory(code);
	// Legacy payloads without an explicit code carry no mapping signal.
	// Fall back conservatively on the message — and NEVER treat 500/502 as
	// rate-limit (that overbreadth is exactly what this contract removes).
	const explicitCode =
		err instanceof Error
			? (readProp(err, ["code", "error_code"]) ??
				readProp(readProp(err, ["cause"]), ["code", "error_code"]))
			: readProp(err, ["code", "error_code"]);
	const hasExplicitCode =
		typeof explicitCode === "string" && explicitCode.length > 0;
	if (!hasExplicitCode && code === "AI_PROVIDER") {
		if (isCancelledMessage(message)) {
			category = "cancelled";
		} else if (
			/401|403|authentication failed|invalid api key|AI_NOT_CONFIGURED|CREDENTIAL_REQUIRED/i.test(
				message,
			)
		) {
			category = "auth";
		} else if (/rate.?limit|\b429\b/i.test(message)) {
			category = "ratelimit";
		} else if (/AI_EMPTY_RESPONSE/.test(message)) {
			category = "empty";
		}
	}
	if (category !== "cancelled" && isCancelledMessage(message)) {
		// An abort wrapping a provider error is still a user cancellation.
		if (/aborted without reason|signal is aborted|^AbortError/i.test(message)) {
			category = "cancelled";
		}
	}

	const retryable =
		category === "ratelimit" ||
		category === "network" ||
		category === "empty" ||
		category === "provider";

	return {
		category,
		code,
		message,
		retryable,
		...(provider !== undefined ? { provider } : {}),
		...(model !== undefined ? { model } : {}),
		status,
		retryAfter,
	};
}

/** Attach structured AgentError fields to an Error without changing its message. */
export function withAgentErrorCause(
	error: Error,
	fields: {
		code?: string | null;
		status?: number | null;
		retryAfter?: number | null;
		provider?: string;
		model?: string;
	},
): Error {
	const cause: Record<string, unknown> = {
		...(fields.code ? { code: fields.code } : {}),
		...(fields.status !== undefined && fields.status !== null
			? { status: fields.status }
			: fields.status === null
				? { status: null }
				: {}),
		...(fields.retryAfter !== undefined && fields.retryAfter !== null
			? { retry_after_secs: fields.retryAfter }
			: fields.retryAfter === null
				? { retry_after_secs: null }
				: {}),
		...(fields.provider ? { provider: fields.provider } : {}),
		...(fields.model ? { model: fields.model } : {}),
	};
	try {
		(error as unknown as Record<string, unknown>).cause = cause;
	} catch {
		// Non-extensible error — caller still gets the message.
	}
	if (fields.code) {
		try {
			(error as unknown as Record<string, unknown>).code = fields.code;
		} catch {
			// ignore
		}
	}
	if (fields.status !== undefined) {
		try {
			(error as unknown as Record<string, unknown>).status = fields.status;
		} catch {
			// ignore
		}
	}
	if (fields.retryAfter !== undefined) {
		try {
			(error as unknown as Record<string, unknown>).retryAfter =
				fields.retryAfter;
		} catch {
			// ignore
		}
	}
	return error;
}

type OpenAIMessage = Record<string, unknown>;
type OpenAITool = Record<string, unknown>;

function dataToDataUrl(
	data: Uint8Array | string | URL,
	mediaType?: string,
): string {
	if (typeof data === "string") return data;
	if (data instanceof URL) return data.href;
	const bytes = data instanceof Uint8Array ? data : new Uint8Array();
	let binary = "";
	for (const byte of bytes) binary += String.fromCharCode(byte);
	const mime = mediaType ?? "application/octet-stream";
	return `data:${mime};base64,${btoa(binary)}`;
}

/** V3 prompt → OpenAI-compatible messages. Returns dropped-part warnings. */
/**
 * Coerce a tool call's input into the JSON **string** the OpenAI chat
 * completions wire format demands for `tool_calls[].function.arguments`.
 *
 * `input` arrives as a string when it came straight off the provider, and as a
 * parsed object once the SDK has validated it against the tool schema (which is
 * exactly what happens when an assistant message is replayed on the next step).
 * Providers reject the object form with HTTP 400. Anything unserializable
 * degrades to `{}` rather than throwing mid-request.
 */
export function serializeToolArguments(input: unknown): string {
	if (typeof input === "string") return input;
	if (input === null || input === undefined) return "{}";
	try {
		return JSON.stringify(input) ?? "{}";
	} catch {
		return "{}";
	}
}

export function translatePrompt(prompt: LanguageModelV3Prompt): {
	messages: OpenAIMessage[];
	warnings: SharedV3Warning[];
} {
	const messages: OpenAIMessage[] = [];
	const warnings: SharedV3Warning[] = [];
	for (const message of prompt) {
		if (message.role === "system") {
			messages.push({ role: "system", content: message.content });
			continue;
		}
		if (message.role === "user") {
			const content: unknown[] = [];
			for (const part of message.content) {
				if (part.type === "text") {
					content.push({ type: "text", text: part.text });
				} else if (part.type === "file") {
					content.push({
						type: "image_url",
						image_url: { url: dataToDataUrl(part.data, part.mediaType) },
					});
				}
			}
			messages.push({ role: "user", content });
			continue;
		}
		if (message.role === "assistant") {
			const texts: string[] = [];
			const toolCalls: unknown[] = [];
			for (const part of message.content) {
				if (part.type === "text") texts.push(part.text);
				else if (part.type === "tool-call") {
					toolCalls.push({
						id: part.toolCallId,
						type: "function",
						function: {
							name: part.toolName,
							// The OpenAI wire format requires
							// `tool_calls[].function.arguments` to be a JSON
							// STRING. By the time an assistant message is
							// replayed, the SDK has already parsed `input` into
							// an object, so passing it through verbatim makes
							// every follow-up request a HTTP 400 ("invalid
							// type for tool_calls[].function.arguments"). This
							// path is only reachable once `doStream` emits
							// `tool-call` parts at all, which is why it never
							// showed before.
							arguments: serializeToolArguments(part.input),
						},
					});
				} else if (part.type === "reasoning") {
					warnings.push({
						type: "other",
						message:
							"Reasoning history is not forwarded to OpenAI-compatible providers.",
					});
				}
			}
			const outgoing: OpenAIMessage = {
				role: "assistant",
				content: texts.join("") || null,
			};
			if (toolCalls.length > 0) outgoing.tool_calls = toolCalls;
			messages.push(outgoing);
			continue;
		}
		if (message.role === "tool") {
			for (const part of message.content) {
				if (part.type === "tool-result") {
					messages.push({
						role: "tool",
						tool_call_id: part.toolCallId,
						content:
							typeof part.output === "string"
								? part.output
								: JSON.stringify(part.output),
					});
				}
			}
		}
	}
	return { messages, warnings };
}

/** V3 tools → OpenAI-compatible tools. Provider-defined tools are skipped. */
export function translateTools(tools: LanguageModelV3CallOptions["tools"]): {
	tools?: OpenAITool[];
	warnings: SharedV3Warning[];
} {
	const warnings: SharedV3Warning[] = [];
	if (!tools || tools.length === 0) return { warnings };
	const outgoing: OpenAITool[] = [];
	for (const tool of tools) {
		if (tool.type !== "function") {
			warnings.push({
				type: "other",
				message: `Provider-defined tool '${tool.type}' is not supported over the gateway and was skipped.`,
			});
			continue;
		}
		outgoing.push({
			type: "function",
			function: {
				name: tool.name,
				description: tool.description,
				parameters: tool.inputSchema,
				...(tool.strict !== undefined ? { strict: tool.strict } : {}),
			},
		});
	}
	return { tools: outgoing.length > 0 ? outgoing : undefined, warnings };
}

export function mapFinishReason(
	raw: string | null | undefined,
): LanguageModelV3FinishReason {
	switch (raw) {
		case "stop":
			return { unified: "stop", raw: raw ?? undefined };
		case "length":
			return { unified: "length", raw: raw ?? undefined };
		case "tool_calls":
			return { unified: "tool-calls", raw: raw ?? undefined };
		case "content_filter":
			return { unified: "content-filter", raw: raw ?? undefined };
		default:
			return { unified: "other", raw: raw ?? undefined };
	}
}

export function mapUsage(
	usage?: { input_tokens: number; output_tokens: number } | null,
): LanguageModelV3Usage {
	return {
		inputTokens: {
			total: usage?.input_tokens,
			noCache: undefined,
			cacheRead: undefined,
			cacheWrite: undefined,
		},
		outputTokens: {
			total: usage?.output_tokens,
			text: undefined,
			reasoning: undefined,
		},
	};
}

function mapMessageToContent(
	message: Record<string, unknown>,
): LanguageModelV3Content[] {
	const content: LanguageModelV3Content[] = [];
	const text = (message.content as string | null) ?? null;
	if (typeof text === "string" && text.length > 0) {
		content.push({ type: "text", text });
	}
	const toolCalls =
		(message.tool_calls as
			| Array<{
					id?: string;
					function?: { name?: string; arguments?: string };
			  }>
			| undefined) ?? [];
	for (const call of toolCalls) {
		content.push({
			type: "tool-call",
			toolCallId: call.id ?? `tool-${content.length}`,
			toolName: call.function?.name ?? "unknown",
			input: call.function?.arguments ?? "{}",
		});
	}
	return content;
}

/**
 * Map an SDK V3 toolChoice onto the OpenAI wire shape (P0-4). Resume turns
 * force the clarified tool via `{type:"tool", toolName}`; without this
 * mapping the choice was dropped before the provider and resumed turns
 * free-associated instead of executing the intended tool.
 */
function mapOpenAiToolChoice(
	choice: LanguageModelV3CallOptions["toolChoice"],
): unknown {
	if (!choice) return undefined;
	switch (choice.type) {
		case "tool":
			return { type: "function", function: { name: choice.toolName } };
		case "auto":
		case "none":
		case "required":
			return choice.type;
	}
}

/**
 * Create the gateway-backed model. `transport` defaults to native Tauri IPC;
 * conformance tests inject a stub — no live key required.
 */
export function createGatewayModel(
	config: GatewayModelConfig,
): LanguageModelV3 {
	const transport: GatewayTransport = config.transport ?? nativeTransport;

	const buildBody = (options: LanguageModelV3CallOptions) => {
		const { messages, warnings: promptWarnings } = translatePrompt(
			options.prompt,
		);
		const { tools, warnings: toolWarnings } = translateTools(options.tools);
		// Correlation: join the live run when there is one; always mint a
		// request id. Rust logs run/req/gen on stream-start — one request,
		// traceable UI → gateway → provider → SSE → tools → final.
		const tele = getRunTelemetry();
		const requestId =
			typeof crypto !== "undefined" && "randomUUID" in crypto
				? crypto.randomUUID().slice(0, 8)
				: `r${Date.now().toString(36)}`;
		const toolChoice = mapOpenAiToolChoice(options.toolChoice);
		return {
			body: {
				providerId: config.providerId,
				baseUrl: config.baseUrl,
				headers: config.headers,
				model: config.model,
				messages,
				tools,
				max_tokens: options.maxOutputTokens,
				temperature: options.temperature,
				...(toolChoice !== undefined ? { tool_choice: toolChoice } : {}),
				runId: tele?.runId ?? null,
				requestId,
				generation: tele?.generation ?? null,
			},
			warnings: [...promptWarnings, ...toolWarnings] as SharedV3Warning[],
		};
	};

	/**
	 * Request-contract snapshot: what THIS request carries to the provider.
	 * Logged per call so any failure can answer "what exactly did Agent X
	 * send?" — run/request/generation correlation plus provider/model/
	 * endpoint identity plus payload SHAPE (counts and byte sizes) only.
	 * Never message content, never key material (the key lives in the Rust
	 * vault and never appears in this file).
	 */
	const snapshotRequest = (body: {
		providerId: string;
		baseUrl?: string;
		model: string;
		messages: OpenAIMessage[];
		tools?: OpenAITool[];
		runId?: string | null;
		requestId?: string;
		generation?: number | null;
	}) => {
		let messagesBytes = 0;
		let toolsBytes = 0;
		try {
			messagesBytes = JSON.stringify(body.messages).length;
			if (body.tools) toolsBytes = JSON.stringify(body.tools).length;
		} catch {
			// Size hints are best-effort; the request itself is unaffected.
		}
		console.log(
			`[ai] request run=${body.runId?.slice(0, 8) ?? "-"} gen=${body.generation ?? "-"} req=${body.requestId ?? "-"} ` +
				`provider=${body.providerId} base=${body.baseUrl ?? "(preset default)"} model=${body.model} ` +
				`msgs=${body.messages.length} msgs_bytes=${messagesBytes} ` +
				`tools=${body.tools?.length ?? 0} tools_bytes=${toolsBytes}`,
		);
	};

	return {
		specificationVersion: "v3",
		provider: "octavius-gateway",
		modelId: `${config.providerId}/${config.model}`,
		supportedUrls: {},

		async doGenerate(
			options: LanguageModelV3CallOptions,
		): Promise<LanguageModelV3GenerateResult> {
			// P0-B: honor the SDK abort signal. Non-streaming generate has NO
			// mid-flight cancel — the native `octavius_ai_generate` invoke,
			// once sent, runs to completion server-side and its result is
			// discarded on abort. So: refuse to send when already aborted, and
			// race the pending invoke against abort so the caller observes
			// AbortError promptly instead of waiting for the provider.
			if (options.abortSignal?.aborted) {
				throw new DOMException("Aborted", "AbortError");
			}
			const { body, warnings } = buildBody(options);
			snapshotRequest(body);
			const pending = gatewayGenerate(body, transport);
			if (!pending)
				throw new Error(
					"AI_GATEWAY_UNAVAILABLE: native AI gateway is not reachable",
				);
			let response: GatewayLlmResponse;
			let onAbort: (() => void) | null = null;
			const abortSignal = options.abortSignal;
			const abortRace = abortSignal
				? new Promise<never>((_, reject) => {
						onAbort = () => reject(new DOMException("Aborted", "AbortError"));
						abortSignal.addEventListener("abort", onAbort, {
							once: true,
						});
					})
				: null;
			try {
				response = abortRace
					? await Promise.race([pending, abortRace])
					: await pending;
			} catch (error) {
				if (error instanceof Error) {
					// Preserve any structured AgentError cause the transport
					// attached; otherwise the AI_* prefix in the message still
					// parses via toAgentError downstream.
					throw error;
				}
				throw new Error(String(error));
			} finally {
				if (onAbort && abortSignal) {
					abortSignal.removeEventListener("abort", onAbort);
				}
			}
			const finishRaw =
				typeof response.finish_reason === "string"
					? response.finish_reason
					: null;
			return {
				content: mapMessageToContent(response.message ?? {}),
				finishReason: mapFinishReason(finishRaw),
				usage: mapUsage(response.usage),
				warnings,
			};
		},

		async doStream(
			options: LanguageModelV3CallOptions,
		): Promise<{ stream: ReadableStream<LanguageModelV3StreamPart> }> {
			const { body, warnings } = buildBody(options);
			void warnings;
			snapshotRequest(body);
			const stream = new ReadableStream<LanguageModelV3StreamPart>({
				start(controller) {
					let textOpen = false;
					let usage: { input_tokens: number; output_tokens: number } | null =
						null;
					// Provider `index` → call id + name + accumulated raw argument JSON. The
					// argument string is what `tool-call.input` must carry, so it
					// is accumulated across every delta for that index rather
					// than reconstructed from the display stream.
					const openCalls = new Map<
						number,
						{ id: string; name: string; args: string }
					>();
					const textId = "text-0";
					const reasoningId = "reasoning-0";
					let reasoningOpen = false;
					// Progress accounting. A run that ends with no answer at all used
					// to look identical to a hang, so we now say so explicitly.
					// sawToolCall latches tool activity BEFORE closeCalls() clears
					// the openCalls map — checking openCalls.size after the clear
					// would always report "no tool calls" (P0-A).
					let sawText = false;
					let sawReasoning = false;
					let sawToolCall = false;
					const eventCounts: Record<string, number> = {};
					// Discriminators/keys of unrecognized channel payloads (metadata
					// only — values never retained). Reported in the empty-response
					// summary so the dropped SSE shape can be identified BEFORE any
					// parser change is attempted.
					const unknownShapes = new Map<string, number>();

					const closeText = () => {
						if (textOpen) {
							textOpen = false;
							controller.enqueue({ type: "text-end", id: textId });
						}
					};
					// Reasoning-first models emit a long thinking prelude before any
					// answer. Forwarding it as real V3 reasoning parts is what keeps
					// the SDK (and the user) aware the run is alive instead of
					// staring at a silent "Thinking…".
					const closeReasoning = () => {
						if (reasoningOpen) {
							reasoningOpen = false;
							controller.enqueue({ type: "reasoning-end", id: reasoningId });
						}
					};
					/**
					 * Close every open tool input, then emit the `tool-call`
					 * part that actually EXECUTES it.
					 *
					 * This is the fix for "the agent reasons correctly and then
					 * does nothing". `tool-input-start/delta/end` are progressive
					 * DISPLAY parts only — the SDK's
					 * `generate-text/execute-tools-from-stream.ts` switches on
					 * `case 'tool-call'` and nothing else, so a stream that
					 * only ever emits the input parts ends the step with the
					 * arguments fully displayed and no tool ever run. That is
					 * exactly the observed shape: the provider finished with
					 * `finish_reason=tool_calls`, the gateway counted dozens of
					 * `tool_call_delta` events, and the run still closed at
					 * step 1 with zero tool executions.
					 *
					 * `input` is the RAW accumulated JSON string, not a parsed
					 * object: the SDK calls `.trim()` on it and routes it through
					 * `safeParseJSON` against the tool's schema. Passing an
					 * object here would throw, and an empty string is handled as
					 * `{}` for no-argument tools.
					 *
					 * `emitToolCalls` is false on the error path: a failed stream's
					 * accumulated arguments are truncated, and executing a
					 * half-parsed call would be worse than not executing it at all.
					 */
					const closeCalls = (emitToolCalls = true) => {
						// All input streams close first, then the executable parts.
						// Interleaving them per call produces an
						// end/call/end/call sequence that is valid but reads as
						// malformed in a transcript and makes the contract harder
						// to assert.
						for (const call of openCalls.values()) {
							controller.enqueue({ type: "tool-input-end", id: call.id });
						}
						if (emitToolCalls) {
							for (const call of openCalls.values()) {
								controller.enqueue({
									type: "tool-call",
									toolCallId: call.id,
									toolName: call.name,
									input: call.args,
								});
							}
						}
						openCalls.clear();
					};
					// Hang guards: a silent provider must surface instead of
					// spinning "Thinking…" forever. `markProgress` runs on every
					// gateway event; the slow timer notifies the UI (which owns
					// the nudge copy); the hard cap aborts and errors the stream.
					let settled = false;
					let firstTokenAt: number | null = null;
					// How many tools THIS request actually carried, so an
					// error can name the payload size that caused it.
					const activeToolCount = body.tools?.length ?? 0;
					// Request-start baseline so `first_token_ms` can be reported
					// for every finished stream, not just slow ones.
					const streamStartedAt = Date.now();
					let slowTimer: ReturnType<typeof setTimeout> | null = null;
					let capTimer: ReturnType<typeof setTimeout> | null = null;
					let onAbort: (() => void) | null = null;
					const settle = () => {
						settled = true;
						if (slowTimer != null) clearTimeout(slowTimer);
						if (capTimer != null) clearTimeout(capTimer);
						slowTimer = null;
						capTimer = null;
						if (onAbort) options.abortSignal?.removeEventListener("abort", onAbort);
						onAbort = null;
					};
					const markProgress = () => {
						if (firstTokenAt == null) firstTokenAt = Date.now();
					};
					const finish = (raw: string | null) => {
						// Snapshot tool presence BEFORE closeCalls() clears the map.
						const hadToolCalls = sawToolCall || openCalls.size > 0;
						settle();
						closeReasoning();
						closeText();
						closeCalls();
						const summary =
							Object.entries(eventCounts)
								.map(([kind, count]) => `${kind}=${count}`)
								.join(" ") || "none";
						const unknownDetail =
							unknownShapes.size > 0
								? ` Unknown shapes: ${[...unknownShapes.entries()]
										.map(([shape, count]) => `${shape}×${count}`)
										.join(", ")}.`
								: "";
						// REASONING-ONLY STEP. A reasoning model can finish a step
						// with `finish_reason=stop` having emitted reasoning but NO
						// text and NO tool call. The old guard treated any reasoning
						// as progress, so this counted as a successful step: the user
						// saw only a "Reasoning" block, the answer never arrived, and
						// the loop burned its whole step budget re-deriving the same
						// plan (observed: steps 1→9 over ~40s, ending in silence).
						// Reasoning is not an answer — surface it.
						const reasoningOnly = sawReasoning && !sawText && !hadToolCalls;
						if (!sawText && !hadToolCalls) {
							// The provider finished without producing a single token we
							// could show. Report it instead of ending the run silently.
							// The event breakdown is the diagnosis: `usage done` with
							// nothing else means the provider stopped with no content
							// (common when a reasoning model chokes on a large tool
							// set); `unknown=N` means payloads arrived that no parser
							// recognized — capture `unknown_shapes` first, then write
							// a regression test, then extend the SSE parser. Never
							// guess the shape. Provider HTTP/model/auth errors arrive
							// as `error` events and keep their own classification —
							// they are never converted into AI_EMPTY_RESPONSE.
							aiTrace(
								reasoningOnly ? "stream-reasoning-only" : "stream-empty",
								kv({
									run: body.runId ?? "-",
									gen: body.generation ?? "-",
									req: body.requestId,
									finish_reason: raw ?? "unknown",
									events: summary,
									unknown_shapes:
										[...unknownShapes.entries()]
											.map(([shape, n]) => `${shape}x${n}`)
											.join(",") || "none",
									note: reasoningOnly
										? "model reasoned then produced no answer and no tool call"
										: undefined,
								}),
							);
							controller.enqueue({
								type: "error",
								error: withAgentErrorCause(
									new Error(
										reasoningOnly
											? `AI_REASONING_ONLY: the model thought (reason=${raw ?? "unknown"}) but produced neither an answer nor a tool call (gateway events: ${summary}).${unknownDetail} This model is struggling with the ${activeToolCount}-tool request it was sent — try a model with a larger context window, or a smaller task.`
											: `AI_EMPTY_RESPONSE: the model finished (reason=${raw ?? "unknown"}) with no text, tool calls, or reasoning. Gateway events: ${summary}.${unknownDetail} Free models often stall on the large editor tool set — try turning OFF 'Send editor tools' in AI settings, or pick another model.`,
									),
									{
										code: reasoningOnly
											? "AI_REASONING_ONLY"
											: "AI_EMPTY_RESPONSE",
									},
								),
							});
							controller.close();
							return;
						}
						controller.enqueue({
							type: "finish",
							usage: mapUsage(usage),
							finishReason: mapFinishReason(raw),
						});
						aiTrace(
							"stream-finish",
							kv({
								run: body.runId ?? "-",
								gen: body.generation ?? "-",
								req: body.requestId,
								finish_reason: raw ?? "unknown",
								saw_text: sawText,
								saw_tool: hadToolCalls,
								saw_reasoning: sawReasoning,
								tok_in: usage?.input_tokens ?? 0,
								tok_out: usage?.output_tokens ?? 0,
								first_token_ms: firstTokenAt
									? firstTokenAt - streamStartedAt
									: "never",
							}),
						);
						controller.close();
					};

					const handle = gatewayStream(
						body,
						(event: import("./gateway-client").GatewayEvent) => {
							markProgress();
							eventCounts[event.type] = (eventCounts[event.type] ?? 0) + 1;
							switch (event.type) {
								case "reasoning": {
									sawReasoning = true;
									if (!reasoningOpen) {
										reasoningOpen = true;
										controller.enqueue({
											type: "reasoning-start",
											id: reasoningId,
										});
									}
									controller.enqueue({
										type: "reasoning-delta",
										id: reasoningId,
										delta: event.delta,
									});
									break;
								}
								case "text_delta": {
									if (event.delta.trim().length > 0) sawText = true;
									closeReasoning();
									if (!textOpen) {
										textOpen = true;
										controller.enqueue({ type: "text-start", id: textId });
									}
									if (event.delta.length > 0) {
										controller.enqueue({
											type: "text-delta",
											id: textId,
											delta: event.delta,
										});
									}
									break;
								}
								case "tool_call_delta": {
									sawToolCall = true;
									closeReasoning();
									closeText();
									let call = openCalls.get(event.index);
									if (!call) {
										call = {
											id: event.id ?? `tool-${event.index}`,
											name: event.name ?? "unknown",
											args: "",
										};
										openCalls.set(event.index, call);
										controller.enqueue({
											type: "tool-input-start",
											id: call.id,
											toolName: call.name,
										});
									}
									// Providers sometimes repeat the tool name on a later
									// delta for the same index; keep the first, which is
									// the authoritative one, so a mid-stream empty name
									// cannot turn into `unknown`.
									if (!call.name || call.name === "unknown") {
										if (event.name) call.name = event.name;
									}
									if (event.arguments.length > 0) {
										call.args += event.arguments;
										controller.enqueue({
											type: "tool-input-delta",
											id: call.id,
											delta: event.arguments,
										});
									}
									break;
								}
								case "usage": {
									usage = {
										input_tokens: event.input_tokens,
										output_tokens: event.output_tokens,
									};
									break;
								}
								case "done": {
									finish(event.finish_reason);
									break;
								}
								case "unknown": {
									// An unrecognized payload: explicitly NOT progress
									// (no saw* flag) and explicitly NOT an error —
									// record its shape for diagnosis. The empty-
									// response guard below reports it.
									const shape = `${event.rawType}:[${event.keys.join(",")}]`;
									unknownShapes.set(shape, (unknownShapes.get(shape) ?? 0) + 1);
									break;
								}
								case "error": {
									settle();
									closeReasoning();
									closeText();
									// Arguments accumulated before the failure are truncated:
									// close the display stream, execute nothing.
									closeCalls(false);
									// Forward the structured AgentError contract: the
									// message stays intact (tests + logs match on the
									// AI_* prefix) and code/status/retry_after travel
									// as the Error cause for toAgentError downstream.
									const code =
										typeof event.code === "string" && event.code.length > 0
											? event.code
											: "AI_PROVIDER";
									const status =
										typeof event.status === "number" ? event.status : null;
									const retryAfter =
										typeof event.retry_after_secs === "number"
											? event.retry_after_secs
											: null;
									// P1: learn tool-less models live. A 400 that
									// names tools/functions means this model
									// rejects function-calling — cache it so the
									// planner stops attaching tools (narrow
									// match: status 400 + tool vocabulary, never
									// a bare 400 which may mean schema issues).
									if (
										status === 400 &&
										/tool\b|function\b|function_calling\b/i.test(event.message)
									) {
										setToolSupport(config.providerId, config.model, false);
									}
									controller.enqueue({
										type: "error",
										error: withAgentErrorCause(new Error(event.message), {
											code,
											status,
											retryAfter,
											provider: config.providerId,
											model: config.model,
										}),
									});
									controller.close();
									break;
								}
							}
						},
						transport,
					);
					if (!handle) {
						settle();
						controller.enqueue({
							type: "error",
							error: withAgentErrorCause(
								new Error(
									"AI_GATEWAY_UNAVAILABLE: native AI gateway is not reachable",
								),
								{ code: "AI_GATEWAY_UNAVAILABLE" },
							),
						});
						controller.close();
						return;
					}
					// A terminal event can arrive during channel registration.
					// Do not install timers or an abort listener after settlement.
					if (settled) {
						void handle.done.catch(() => undefined);
						return;
					}
					// P0-B: pre-check the SDK abort signal BEFORE attaching the
					// listener. An already-aborted run never starts timers or
					// listeners — settle, cancel the native stream, close, return.
					if (options.abortSignal?.aborted) {
						settle();
						try {
							handle.cancel();
						} catch {
							// Cancel is best-effort; close below is the signal.
						}
						try {
							controller.close();
						} catch {
							// Already closed — harmless.
						}
						return;
					}
					slowTimer = setTimeout(() => {
						slowTimer = null;
						if (!settled && firstTokenAt == null) {
							try {
								const scope = globalThis as unknown as {
									dispatchEvent?: (event: unknown) => boolean;
								};
								if (
									typeof CustomEvent !== "undefined" &&
									typeof scope.dispatchEvent === "function"
								) {
									scope.dispatchEvent(
										new CustomEvent(AI_SLOW_EVENT, {
											detail: { elapsedMs: gatewayFirstTokenMs },
										}),
									);
								}
							} catch {
								// Non-DOM host (unit tests) — the hard cap below still fires.
							}
						}
					}, gatewayFirstTokenMs);
					capTimer = setTimeout(() => {
						if (settled) return;
						settle();
						try {
							handle.cancel();
						} catch {
							// Cancel is best-effort; the error part below is the signal.
						}
						try {
							controller.enqueue({
								type: "error",
								error: withAgentErrorCause(
									new Error(
										"AI_PROVIDER_TIMEOUT: no response from the provider — the free tier may be queued. Try again or switch models.",
									),
									{ code: "AI_PROVIDER_TIMEOUT" },
								),
							});
							controller.close();
						} catch {
							// Consumer already gone — nothing to report to.
						}
					}, gatewayHardCapMs);
					onAbort = () => {
							settle();
							handle.cancel();
							try {
								controller.close();
							} catch {
								// Already closed by a terminal event — harmless.
							}
						};
					options.abortSignal?.addEventListener("abort", onAbort, { once: true });
					void handle.done.catch((error: unknown) => {
						settle();
						try {
							controller.enqueue({
								type: "error",
								error:
									error instanceof Error ? error : new Error(String(error)),
							});
							controller.close();
						} catch {
							// Consumer already gone — nothing to report to.
						}
					});
				},
			});
			return { stream };
		},
	};
}
