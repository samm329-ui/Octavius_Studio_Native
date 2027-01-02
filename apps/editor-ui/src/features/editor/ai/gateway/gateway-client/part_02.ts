// Part 2 of the split module (mechanical; logic unchanged).
import type {
	GatewayAgentProbeReport,
	GatewayChatBody,
	GatewayConnectionTest,
	GatewayEvent,
	GatewayStreamHandle,
	GatewayTransport,
} from "./part_01";
import {
	graceMaxMs,
	graceQuietMs,
	nativeTransport,
	randomStreamId,
} from "./part_01";
export function gatewayStream(
	body: Omit<GatewayChatBody, "stream"> & {
		providerId: string;
		baseUrl?: string;
		headers?: Record<string, string>;
		streamId?: string;
		runId?: string | null;
		requestId?: string;
		generation?: number | null;
	},
	onEvent: (event: GatewayEvent) => void,
	transport: GatewayTransport = nativeTransport,
): GatewayStreamHandle | null {
	// Terminal events own the channel's lifetime. The Rust command returns
	// `Ok(stream_id)` as soon as its loop ends, and that invoke response can
	// arrive BEFORE the channel events it already emitted (they travel as
	// separate IPC messages). Disposing on invoke resolution therefore used to
	// unregister the callback and DROP the final `error`/`done` — the consumer
	// never settled and only the hard timeout ever reported anything. That is
	// how a real provider error surfaced to the user as "AI_PROVIDER_TIMEOUT".
	let settleRef: () => void = () => undefined;
	let graceTimer: ReturnType<typeof setTimeout> | null = null;
	let sawTerminal = false;
	let settled = false;
	let cancelled = false;
	let seenEvents = 0;
	let lastEventAt = Date.now();
	// Assigned from the channel's OWN id. Reading the `channel` binding from
	// inside this callback is a temporal-dead-zone ReferenceError for any
	// transport that delivers an event synchronously during
	// registerChannel (every injected test transport does), and because the
	// throw happens BEFORE the try below it silently DROPS that event — the
	// stream then reports AI_EMPTY_RESPONSE with a provider that did answer.
	// Tauri delivers asynchronously so this stayed latent; the number is only
	// diagnostic, so read it from a variable that is always initialised.
	let channelId = -1;
	const channel = transport.registerChannel((event) => {
		seenEvents += 1;
		lastEventAt = Date.now();
		// Record the terminal flag BEFORE handing the event to the consumer.
		// The consumer's handler can throw — e.g. `finish()` enqueueing onto a
		// controller the SDK already closed — and that exception escaped this
		// wrapper before the flag was set, so the backstop then reported
		// "stream ended without a final event" even though `done` had just
		// arrived. That masked every real outcome, including provider 429s.
		const isTerminal = event.type === "done" || event.type === "error";
		if (isTerminal) sawTerminal = true;
		if (typeof console !== "undefined") {
			// One line per stream, not per event: proves what actually reached
			// the callback when a run misbehaves.
			if (isTerminal) {
				console.log(
					`[ai] terminal event received: ${event.type} (events so far: ${seenEvents})`,
				);
			} else if (seenEvents === 1) {
				console.log(
					`[ai] first gateway event: ${event.type} (channel callback id ${channelId})`,
				);
			}
		}
		try {
			onEvent(event);
		} catch {
			// A consumer-side failure must not corrupt our terminal bookkeeping.
		}
		if (isTerminal) settleRef();
	});
	if (!channel) return null;
	channelId = channel.id;
	const streamId = body.streamId ?? randomStreamId();
	const settle = () => {
		if (settled) return;
		settled = true;
		if (graceTimer != null) clearTimeout(graceTimer);
		channel.dispose();
	};
	settleRef = settle;
	// A transport may deliver a terminal event during channel registration.
	if (sawTerminal) settle();
	const {
		providerId,
		baseUrl,
		headers,
		streamId: _ignored,
		runId,
		requestId,
		generation,
		...rest
	} = body;
	// Rust's `octavius_ai_stream` returns ONLY after its read loop has ended, so
	// the invoke resolution is AUTHORITATIVE: the provider is done. Any channel
	// event it emitted before returning is already queued for the webview, so a
	// short grace lets those land and then we close deterministically.
	//
	// The previous 5s "no terminal event => TRUNCATED" verdict was a guess, and
	// it was wrong often enough to overwrite real outcomes (every successful
	// answer, and every provider 429) with a fake error. Now: synthesize the
	// terminal event the provider effectively sent — but only once the channel
	// has gone QUIET. A fixed 400ms cutoff fired while late deltas were still
	// landing and reported AI_EMPTY_RESPONSE for answers that were merely slow
	// to cross the IPC bridge; re-arming while events arrive removes that race
	// while staying deterministic (absolute cap, no hangs).
	const armGraceTimer = () => {
		if (settled) return;
		const deadline = Date.now() + graceMaxMs;
		const tick = () => {
			graceTimer = null;
			if (settled || sawTerminal || cancelled) return;
			if (Date.now() - lastEventAt < graceQuietMs && Date.now() < deadline) {
				graceTimer = setTimeout(tick, graceQuietMs);
				return;
			}
			const received = seenEvents;
			settle();
			if (received === 0) {
				// Nothing at all arrived: a real failure, and worth saying so.
				onEvent({
					type: "error",
					message:
						"AI_EMPTY_STREAM: the provider returned no events at all. The free tier may be rejecting or queuing this model.",
					code: "AI_EMPTY_STREAM",
				});
				return;
			}
			// Deltas arrived but the terminal event did not. The stream is over
			// (the command returned) and the channel is quiet, so finish it; a
			// genuinely empty answer is then reported by the model's own
			// empty-response guard, with the real content preserved.
			onEvent({ type: "done", finish_reason: "stop" });
		};
		graceTimer = setTimeout(tick, 400);
	};
	const done = (async (): Promise<string> => {
		try {
			await transport.invoke<string>("octavius_ai_stream", {
				request: {
					provider_id: providerId,
					base_url: baseUrl ?? null,
					headers: headers ?? null,
					max_tokens: rest.max_tokens ?? null,
					temperature: rest.temperature ?? null,
					stream_id: streamId,
					run_id: runId ?? null,
					request_id: requestId ?? null,
					generation: generation ?? null,
					...rest,
				},
				// Tauri maps top-level args camelCase → snake_case (`onEvent` →
				// `on_event`), and `Channel<T>` deserializes from the string
				// `"__CHANNEL__:<id>"` (tauri/ipc/channel.rs `CommandArg` impl) —
				// a bare numeric id or snake_case key is rejected as invalid args.
				onEvent: `__CHANNEL__:${channel.id}`,
			});
			armGraceTimer();
			return streamId;
		} catch (error) {
			// An invoke rejection (invalid args, command missing) is terminal and
			// must close the stream; the caller's `.catch` reports it.
			settle();
			throw error;
		}
	})();
	return {
		streamId,
		done,
		cancel: () => {
			cancelled = true;
			settle();
			void transport
				.invoke<boolean>("octavius_ai_cancel", { streamId })
				?.catch(() => console.warn("[ai] Native stream cancellation could not be confirmed"));
		},
	};
}
export function gatewayDiscover(
	providerId: string,
	baseUrl?: string,
	transport: GatewayTransport = nativeTransport,
): Promise<string[]> | null {
	return transport.invoke<string[]>("octavius_ai_discover", {
		providerId,
		baseUrl: baseUrl ?? null,
	});
}
export function gatewayTest(
	providerId: string,
	model: string,
	baseUrl?: string,
	transport: GatewayTransport = nativeTransport,
): Promise<GatewayConnectionTest> | null {
	return transport.invoke<GatewayConnectionTest>("octavius_ai_test", {
		providerId,
		baseUrl: baseUrl ?? null,
		model,
	});
}
/**
 * P0-B: two-turn agent-path probe. Unlike `gatewayTest` (non-streaming,
 * no tools), this runs the REAL agent contract server-side: streaming +
 * tool-call emission + local side-effect-free ping execution + tool-result
 * round-trip + final text. The Rust command returns a per-step report; a
 * passing report proves the Agent X inference path, not just reachability.
 */
export function gatewayAgentProbe(
	providerId: string,
	model: string,
	baseUrl?: string,
	transport: GatewayTransport = nativeTransport,
): Promise<GatewayAgentProbeReport> | null {
	return transport.invoke<GatewayAgentProbeReport>("octavius_ai_stream_probe", {
		providerId,
		baseUrl: baseUrl ?? null,
		model,
	});
}
