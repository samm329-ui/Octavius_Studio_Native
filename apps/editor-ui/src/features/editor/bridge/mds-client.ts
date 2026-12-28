/**
 * bridge/mds-client.ts
 *
 * Frontend half of OCTAVIUS MDS (Master Diagnostic Session).
 *
 * Design constraints (see OCTAVIUS_MDS_ARCHITECTURE.md):
 *  - Inactive by default: every function is a cheap no-op until the shell
 *    reports an active MDS session (`octavius_mds_start`).
 *  - No new visible UI. No React coupling; importable from plain modules.
 *  - Bounded memory: event queue is capped (MAX_QUEUE) and drops oldest with
 *    explicit counters. Flush is batched; no per-event IPC round trip except
 *    user interactions (needed to exit idle immediately without losing the
 *    first event).
 *  - No circular import with `native-invoke.ts`: this module talks to
 *    `window.__TAURI_INTERNALS__` directly, and `native-invoke.ts` imports
 *    this module for IPC span timing.
 *  - Frontend-originated trace/span ids live in a high numeric range
 *    (FRONTEND_ID_BASE) so they can never collide with Rust-allocated ids
 *    (which start at 1 and increment per session).
 *  - Frontend timestamps use `performance.now()` and are converted to the MDS
 *    monotonic nanosecond domain through `octavius_mds_clock_sync`; if the
 *    clock has not been synced yet, events are stored with raw perf time and
 *    converted at flush time once the offset is known.
 */

export type MdsOutcome =
	| "ok"
	| "error"
	| "cancelled"
	| "timeout"
	| "rejected"
	| "skipped"
	| "unknown";

export type MdsErrorClass =
	| "none"
	| "user_input"
	| "timeout"
	| "cancelled"
	| "io"
	| "serialization"
	| "ipc"
	| "media_decode"
	| "media_format"
	| "render"
	| "gpu"
	| "memory_pressure"
	| "lock"
	| "inference"
	| "export"
	| "unknown";

export interface MdsEventFields {
	kind: string;
	subsystem: string;
	op: string;
	trace_id?: number;
	span_id?: number;
	parent_span_id?: number;
	outcome?: MdsOutcome;
	error_class?: MdsErrorClass;
	input_id?: string;
	output_id?: string;
	payload_bytes?: number;
	input_bytes?: number;
	output_bytes?: number;
	frame_index?: number;
	generation?: number;
	revision?: number;
	pts_us?: number;
	detail?: string;
	thread?: string;
}

interface PendingEvent {
	fields: MdsEventFields;
	/** `performance.now()` nanoseconds at span start (or event time). */
	startPerfNs: number;
	/** Present only for spans. */
	endPerfNs?: number;
	wallMs?: number;
}

export interface MdsClientStats {
	active: boolean;
	phase: string;
	sessionId: string | null;
	effectiveProfile: string;
	queued: number;
	sent: number;
	dropped: number;
	flushes: number;
	flushFailures: number;
	ipcSpans: number;
	clockSynced: boolean;
}

export interface MdsOperationOptions {
	input_id?: string;
	detail?: string;
	payload_bytes?: number;
}

export interface MdsOperationHandle {
	traceId: number;
	spanId: number;
	/** Append/overwrite the human-readable detail before finishing. */
	setDetail(detail: string): void;
	end(outcome?: MdsOutcome, detail?: string, outputId?: string): void;
	fail(errorClass: MdsErrorClass, detail?: string): void;
}

const MAX_QUEUE = 1024;
const MAX_BATCH = 256;
const FLUSH_THRESHOLD = 48;
const FLUSH_DEBOUNCE_MS = 300;
const STATUS_POLL_MS = 4000;
const POINTER_MOVE_THROTTLE_MS = 1000;
const FRONTEND_ID_BASE = 4_000_000_000;
const FLUSH_FAILURE_BACKOFF_MS = 2000;

interface TauriInternals {
	invoke<T>(cmd: string, payload?: unknown): Promise<T>;
}

function getInternals(): TauriInternals | null {
	if (typeof window === "undefined") return null;
	const internals = (
		window as unknown as { __TAURI_INTERNALS__?: Partial<TauriInternals> }
	).__TAURI_INTERNALS__;
	if (!internals || typeof internals.invoke !== "function") return null;
	return internals as TauriInternals;
}

let testInvokeHandler:
	| ((cmd: string, args?: Record<string, unknown>) => Promise<unknown>)
	| null = null;

function rawInvoke<T>(command: string, args?: Record<string, unknown>): Promise<T> | null {
	if (testInvokeHandler) return testInvokeHandler(command, args) as Promise<T>;
	const internals = getInternals();
	if (!internals) return null;
	return internals.invoke<T>(command, args);
}

function perfNowNs(): number {
	if (typeof performance !== "undefined" && typeof performance.now === "function") {
		return Math.round(performance.now() * 1_000_000);
	}
	return Date.now() * 1_000_000;
}

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

let active = false;
let phase = "none";
let sessionId: string | null = null;
let effectiveProfile = "none";
let queue: PendingEvent[] = [];
let sentCount = 0;
let droppedCount = 0;
let flushCount = 0;
let flushFailureCount = 0;
let ipcSpanCount = 0;
let clockSynced = false;
let monoOffsetNs = 0;
let flushTimer: ReturnType<typeof setTimeout> | null = null;
let nextFlushAllowedAt = 0;
let statusTimer: ReturnType<typeof setInterval> | null = null;
let listenersInstalled = false;
let nextFrontendId = FRONTEND_ID_BASE + (Date.now() % 1_000_000) * 1000;
let lastPointerMoveSentAt = 0;
let lastStatusRefreshAt = 0;
let pendingFirstInteraction: PendingEvent | null = null;
let refreshInFlight: Promise<void> | null = null;

interface DispatchTraceContext {
	traceId: number;
	parentSpanId: number;
}

let currentOperation: { traceId: number; spanId: number } | null = null;
let currentDispatchTrace: DispatchTraceContext | null = null;

function allocFrontendId(): number {
	nextFrontendId += 1;
	return nextFrontendId;
}

export function isMdsActive(): boolean {
	return active;
}

export function mdsClientStats(): MdsClientStats {
	return {
		active,
		phase,
		sessionId,
		effectiveProfile,
		queued: queue.length,
		sent: sentCount,
		dropped: droppedCount,
		flushes: flushCount,
		flushFailures: flushFailureCount,
		ipcSpans: ipcSpanCount,
		clockSynced,
	};
}

// ---------------------------------------------------------------------------
// Clock sync
// ---------------------------------------------------------------------------

async function syncClock(): Promise<void> {
	const pending = rawInvoke<{ mds_mono_ns: number; wall_ms: number; active: boolean }>(
		"octavius_mds_clock_sync",
	);
	if (!pending) return;
	const p0 = perfNowNs();
	try {
		const anchor = await pending;
		const p1 = perfNowNs();
		if (anchor && typeof anchor.mds_mono_ns === "number" && anchor.mds_mono_ns > 0) {
			const perfMid = Math.round((p0 + p1) / 2);
			monoOffsetNs = Math.round(anchor.mds_mono_ns - perfMid);
			clockSynced = true;
		}
	} catch {
		// Leave unsynced; timestamps fall back to raw perf ns.
	}
}

// ---------------------------------------------------------------------------
// State refresh
// ---------------------------------------------------------------------------

export function refreshMdsState(): Promise<void> {
	if (refreshInFlight) return refreshInFlight;
	const pending = rawInvoke<{
		phase?: string;
		active?: boolean;
		session_id?: string;
		effective_profile?: string;
	}>("octavius_mds_status");
	if (!pending) return Promise.resolve();
	lastStatusRefreshAt = Date.now();
	refreshInFlight = pending
		.then((status) => {
			const wasActive = active;
			phase = typeof status?.phase === "string" ? status.phase : "none";
			sessionId = typeof status?.session_id === "string" ? status.session_id : null;
			effectiveProfile =
				typeof status?.effective_profile === "string" ? status.effective_profile : "none";
			active = phase === "recording" && status?.active === true;
			if (active && !wasActive) {
				void onBecameActive();
			} else if (!active && wasActive) {
				onBecameInactive();
			}
		})
		.catch(() => {
			// Keep previous state on transient IPC failure.
		})
		.finally(() => {
			refreshInFlight = null;
		});
	return refreshInFlight;
}

async function onBecameActive(): Promise<void> {
	await syncClock();
	// Never lose the first interaction that exits idle while the state poll
	// was still in flight.
	const first = pendingFirstInteraction;
	pendingFirstInteraction = null;
	if (first && active) {
		queue.unshift(first);
		scheduleFlush();
	}
}

function onBecameInactive(): void {
	queue = [];
	pendingFirstInteraction = null;
	if (flushTimer !== null) {
		clearTimeout(flushTimer);
		flushTimer = null;
	}
}

// ---------------------------------------------------------------------------
// Queue / flush
// ---------------------------------------------------------------------------

function enqueue(ev: PendingEvent): void {
	if (!active) {
		// Keep one pending interaction so a terminal-started session does not
		// lose the very first user action.
		if (ev.fields.kind === "user_interaction" && !pendingFirstInteraction) {
			pendingFirstInteraction = ev;
			void refreshMdsState();
		}
		return;
	}
	if (queue.length >= MAX_QUEUE) {
		queue.shift();
		droppedCount += 1;
	}
	queue.push(ev);
	if (queue.length >= FLUSH_THRESHOLD) {
		void flushMdsEvents();
	} else {
		scheduleFlush();
	}
}

function scheduleFlush(): void {
	if (flushTimer !== null) return;
	flushTimer = setTimeout(() => {
		flushTimer = null;
		void flushMdsEvents();
	}, FLUSH_DEBOUNCE_MS);
}

function serializeEvent(ev: PendingEvent): Record<string, unknown> {
	const offset = clockSynced ? monoOffsetNs : 0;
	const out: Record<string, unknown> = {
		...ev.fields,
	};
	if (out.trace_id === undefined) delete out.trace_id;
	if (out.span_id === undefined) delete out.span_id;
	if (out.parent_span_id === undefined) delete out.parent_span_id;
	const startMono = Math.round(ev.startPerfNs + offset);
	out.start_mono_ns = startMono;
	if (ev.endPerfNs !== undefined) {
		const endMono = Math.round(ev.endPerfNs + offset);
		out.end_mono_ns = endMono;
		out.duration_ns = Math.max(0, endMono - startMono);
	}
	if (ev.wallMs !== undefined) out.wall_ms = ev.wallMs;
	return out;
}

export async function flushMdsEvents(): Promise<void> {
	if (!active) return;
	if (queue.length === 0) return;
	if (Date.now() < nextFlushAllowedAt) return;
	const batch = queue.splice(0, Math.min(MAX_BATCH, queue.length));
	const events = batch.map(serializeEvent);
	const pending = rawInvoke<{ accepted?: number; rejected?: number }>(
		"octavius_mds_record_events",
		{ events },
	);
	if (!pending) {
		// Not a native shell: restore nothing, count as dropped.
		droppedCount += batch.length;
		return;
	}
	try {
		const result = await pending;
		if (!result || typeof result.accepted !== "number" || typeof result.rejected !== "number" ||
			result.accepted < 0 || result.rejected < 0 || result.accepted + result.rejected !== batch.length) {
			throw new Error("Invalid native telemetry receipt");
		}
		flushCount += 1;
		sentCount += result.accepted;
		droppedCount += result.rejected;
	} catch {
		flushFailureCount += 1;
		droppedCount += batch.length;
		nextFlushAllowedAt = Date.now() + FLUSH_FAILURE_BACKOFF_MS;
	}
	if (queue.length > 0 && active) scheduleFlush();
}

// ---------------------------------------------------------------------------
// Spans / points
// ---------------------------------------------------------------------------

export function mdsRecordPoint(
	subsystem: string,
	op: string,
	opts: Partial<MdsEventFields> = {},
): void {
	if (!active) return;
	// Points recorded inside an operation scope are attributed to that trace
	// (explicit ids in `opts` win).
	const inherited: Partial<MdsEventFields> =
		currentOperation && opts.trace_id === undefined
			? {
					trace_id: currentOperation.traceId,
					parent_span_id: opts.parent_span_id ?? currentOperation.spanId,
					span_id: opts.span_id ?? allocFrontendId(),
				}
			: {};
	enqueue({
		fields: {
			kind: opts.kind ?? "point",
			subsystem,
			op,
			...inherited,
			...opts,
		},
		startPerfNs: perfNowNs(),
		wallMs: Date.now(),
	});
}

export function mdsBeginOperation(
	subsystem: string,
	op: string,
	opts: MdsOperationOptions = {},
): MdsOperationHandle | null {
	if (!active) return null;
	const traceId = currentOperation ? currentOperation.traceId : allocFrontendId();
	const spanId = allocFrontendId();
	const parentSpanId = currentOperation ? currentOperation.spanId : 0;
	const startPerfNs = perfNowNs();
	const fields: MdsEventFields = {
		kind: "span",
		subsystem,
		op,
		trace_id: traceId,
		span_id: spanId,
		parent_span_id: parentSpanId,
		input_id: opts.input_id,
		payload_bytes: opts.payload_bytes,
		detail: opts.detail,
	};
	let finished = false;
	const handle: MdsOperationHandle = {
		traceId,
		spanId,
		setDetail(detail: string) {
			fields.detail = detail;
		},
		end(outcome: MdsOutcome = "ok", detail?: string, outputId?: string) {
			if (finished) return;
			finished = true;
			if (detail !== undefined) fields.detail = detail;
			if (outputId !== undefined) fields.output_id = outputId;
			fields.outcome = outcome;
			enqueue({
				fields,
				startPerfNs,
				endPerfNs: perfNowNs(),
				wallMs: Date.now(),
			});
		},
		fail(errorClass: MdsErrorClass, detail?: string) {
			if (finished) return;
			finished = true;
			if (detail !== undefined) fields.detail = detail;
			fields.outcome = "error";
			fields.error_class = errorClass;
			enqueue({
				fields,
				startPerfNs,
				endPerfNs: perfNowNs(),
				wallMs: Date.now(),
			});
		},
	};
	return handle;
}

/**
 * Run `fn` inside an MDS operation scope so commands dispatched
 * synchronously inside it become child spans of the same trace.
 */
export function withMdsOperation<T>(
	subsystem: string,
	op: string,
	opts: MdsOperationOptions,
	fn: (handle: MdsOperationHandle | null) => T,
): T {
	const handle = mdsBeginOperation(subsystem, op, opts);
	const prev = currentOperation;
	if (handle) currentOperation = { traceId: handle.traceId, spanId: handle.spanId };
	let result: T;
	try {
		result = fn(handle);
	} catch (error) {
		currentOperation = prev;
		handle?.fail("unknown", error instanceof Error ? error.message : String(error));
		throw error;
	}
	currentOperation = prev;
	if (result && typeof (result as { then?: unknown }).then === "function") {
		const promise = result as unknown as Promise<unknown>;
		return promise.then(
			(value) => {
				handle?.end("ok");
				return value;
			},
			(error) => {
				handle?.fail("unknown", error instanceof Error ? error.message : String(error));
				throw error;
			},
		) as unknown as T;
	}
	handle?.end("ok");
	return result;
}

/** Trace context for `octavius_dispatch` (consumed synchronously). */
export function currentMdsDispatchTrace(): DispatchTraceContext | null {
	return currentDispatchTrace;
}

/**
 * Wrap a dispatch call so its frontend span and the Rust `octavius_dispatch`
 * span share one trace id. Nested inside `withMdsOperation`, the dispatch is a
 * child span of that operation.
 */
export function withMdsDispatchTrace<T>(
	commandType: string,
	fn: () => T,
): T {
	if (!active) return fn();
	const traceId = currentOperation ? currentOperation.traceId : allocFrontendId();
	const spanId = allocFrontendId();
	const parentSpanId = currentOperation ? currentOperation.spanId : 0;
	const startPerfNs = perfNowNs();
	const fields: MdsEventFields = {
		kind: "command",
		subsystem: "fe-bridge",
		op: `dispatch:${commandType}`,
		trace_id: traceId,
		span_id: spanId,
		parent_span_id: parentSpanId,
		input_id: `cmd:${commandType}`,
	};
	const prevTrace = currentDispatchTrace;
	currentDispatchTrace = { traceId, parentSpanId: spanId };
	const finish = (outcome: MdsOutcome, errorClass: MdsErrorClass, detail?: string) => {
		fields.outcome = outcome;
		if (errorClass !== "none") fields.error_class = errorClass;
		if (detail !== undefined) fields.detail = detail;
		enqueue({ fields, startPerfNs, endPerfNs: perfNowNs(), wallMs: Date.now() });
	};
	try {
		const result = fn();
		// Context is only valid for the synchronous call that builds the IPC
		// args; restore immediately so concurrent dispatches never inherit it.
		currentDispatchTrace = prevTrace;
		if (result && typeof (result as { then?: unknown }).then === "function") {
			const promise = result as unknown as Promise<unknown>;
			return promise.then(
				(value) => {
					finish(
						value === false ? "rejected" : "ok",
						value === false ? "user_input" : "none",
						`native=${String(value)}`,
					);
					return value;
				},
				(error) => {
					finish("error", "ipc", error instanceof Error ? error.message : String(error));
					throw error;
				},
			) as unknown as T;
		}
		finish("ok", "none");
		return result;
	} catch (error) {
		currentDispatchTrace = prevTrace;
		finish("error", "unknown", error instanceof Error ? error.message : String(error));
		throw error;
	}
}

// ---------------------------------------------------------------------------
// IPC timing (called from native-invoke.ts)
// ---------------------------------------------------------------------------

const IPC_TRACE_EXCLUDE = new Set([
	"octavius_playback_tick",
	"octavius_preview_ack",
	"octavius_preview_fetched",
	"octavius_preview_diag",
	"octavius_audio_session_playhead",
	"octavius_audio_session_is_active",
	"octavius_audio_session_is_playing",
	"octavius_resource_telemetry_summary",
]);

function shouldTraceIpc(command: string): boolean {
	if (!active) return false;
	if (command.startsWith("octavius_mds_")) return false;
	if (IPC_TRACE_EXCLUDE.has(command)) return false;
	return true;
}

/**
 * Estimate the serialized payload size without JSON.stringify (large base64 /
 * typed arrays would make stringify itself a measurable overhead).
 */
export function estimatePayloadBytes(value: unknown, budget = 1_000_000): number {
	let total = 0;
	const stack: unknown[] = [value];
	let visited = 0;
	while (stack.length > 0 && total < budget && visited < 5000) {
		visited += 1;
		const cur = stack.pop();
		if (cur === null || cur === undefined) continue;
		const t = typeof cur;
		if (t === "string") {
			total += (cur as string).length * 2;
		} else if (t === "number" || t === "boolean") {
			total += 8;
		} else if (ArrayBuffer.isView(cur)) {
			total += (cur as ArrayBufferView).byteLength;
		} else if (cur instanceof ArrayBuffer) {
			total += cur.byteLength;
		} else if (Array.isArray(cur)) {
			if (cur.length > 200) {
				// Count length + first/last sample; bounded.
				total += cur.length * 8;
				stack.push(cur[0], cur[cur.length - 1]);
			} else {
				for (const item of cur) stack.push(item);
			}
		} else if (t === "object") {
			for (const key of Object.keys(cur as Record<string, unknown>)) {
				total += key.length * 2 + 4;
				stack.push((cur as Record<string, unknown>)[key]);
			}
		}
	}
	return total;
}

export function mdsTrackIpc<T>(
	command: string,
	args: Record<string, unknown> | undefined,
	startPerfNs: number,
	pending: Promise<T>,
): void {
	if (!shouldTraceIpc(command)) return;
	ipcSpanCount += 1;
	const trace = currentDispatchTrace;
	const fields: MdsEventFields = {
		kind: "ipc",
		subsystem: "ipc",
		op: command,
		trace_id: trace ? trace.traceId : undefined,
		span_id: allocFrontendId(),
		parent_span_id: trace ? trace.parentSpanId : undefined,
		payload_bytes: estimatePayloadBytes(args),
	};
	pending.then(
		() => {
			fields.outcome = "ok";
			enqueue({ fields, startPerfNs, endPerfNs: perfNowNs(), wallMs: Date.now() });
		},
		(error) => {
			fields.outcome = "error";
			fields.error_class = "ipc";
			fields.detail = error instanceof Error ? error.message : String(error);
			enqueue({ fields, startPerfNs, endPerfNs: perfNowNs(), wallMs: Date.now() });
		},
	);
}

// ---------------------------------------------------------------------------
// User interactions
// ---------------------------------------------------------------------------

function describeTarget(target: EventTarget | null): string {
	if (!target || typeof target !== "object") return "unknown";
	const el = target as Element;
	const tag = typeof el.tagName === "string" ? el.tagName.toLowerCase() : "unknown";
	const testId =
		typeof el.getAttribute === "function"
			? el.getAttribute("data-testid") ?? el.getAttribute("data-mds-id") ?? null
			: null;
	return testId ? `${tag}[${testId}]` : tag;
}

function targetSubsystem(target: EventTarget | null): string {
	if (!target || typeof target !== "object") return "ui-shell";
	const el = target as Element;
	if (typeof el.closest === "function") {
		const explicit = el.closest("[data-mds-subsystem]");
		const raw = explicit?.getAttribute?.("data-mds-subsystem");
		if (raw) return raw;
		if (el.closest("[data-timeline], .timeline, [data-testid*='timeline']")) return "ui-timeline";
		if (el.closest("[data-panel], [role='tabpanel']")) return "ui-panels";
	}
	return "ui-shell";
}

const INTERACTION_EVENTS: Array<{ dom: string; kind: string; capture?: boolean }> = [
	{ dom: "pointerdown", kind: "click", capture: true },
	{ dom: "keydown", kind: "key", capture: true },
	{ dom: "input", kind: "text_input", capture: true },
	{ dom: "change", kind: "control", capture: true },
	{ dom: "wheel", kind: "wheel", capture: true },
	{ dom: "scroll", kind: "scroll", capture: true },
	{ dom: "dragstart", kind: "drag_start", capture: true },
	{ dom: "dragend", kind: "drag_end", capture: true },
	{ dom: "selectionchange", kind: "selection", capture: true },
];

/**
 * Record a user interaction immediately (not batched): the Rust activity
 * manager must observe meaningful input without flush delay so the idle state
 * exits on the first event. Pointer movement alone is never meaningful and is
 * throttled separately.
 */
export function noteMdsInteraction(
	kind: string,
	detail?: { target?: string; extra?: string },
): void {
	if (!active) {
		if (typeof window !== "undefined") void refreshMdsState();
		const event = buildInteractionEvent(kind, detail);
		if (event && !pendingFirstInteraction) pendingFirstInteraction = event;
		return;
	}
	const event = buildInteractionEvent(kind, detail);
	const pending = rawInvoke<{
		meaningful?: boolean;
		accepted?: boolean;
		activity?: { measurement_state?: string; effective_profile?: string };
	}>("octavius_mds_record_interaction", {
		kind,
		event: event ? serializeEvent(event) : null,
	});
	if (!pending) return;
	void pending
		.then((reply) => {
			if (reply?.activity?.measurement_state) {
				effectiveProfile = reply.activity.effective_profile ?? effectiveProfile;
			}
		})
		.catch(() => {});
}

function buildInteractionEvent(
	kind: string,
	detail?: { target?: string; extra?: string },
): PendingEvent | null {
	if (kind === "pointer_move") return null;
	return {
		fields: {
			kind: "user_interaction",
			subsystem: "ui-shell",
			op: kind,
			input_id: detail?.target ? `target:${detail.target}` : undefined,
			detail: detail?.extra,
			trace_id: currentOperation?.traceId,
			parent_span_id: currentOperation?.spanId,
			span_id: currentOperation ? allocFrontendId() : undefined,
		},
		startPerfNs: perfNowNs(),
		wallMs: Date.now(),
	};
}

export function noteMdsPointerMove(): void {
	if (!active) return;
	const now = Date.now();
	if (now - lastPointerMoveSentAt < POINTER_MOVE_THROTTLE_MS) return;
	lastPointerMoveSentAt = now;
	const pending = rawInvoke("octavius_mds_record_interaction", {
		kind: "pointer_move",
		event: null,
	});
	if (pending) void pending.catch(() => {});
}

export function noteMdsRuntimeActivity(): void {
	if (!active) return;
	const pending = rawInvoke("octavius_mds_note_runtime_activity");
	if (pending) void pending.catch(() => {});
}

export function mdsRecordVisualState(record: Record<string, unknown>): Promise<unknown> {
	if (!active) return Promise.resolve({ accepted: false, reason: "inactive" });
	const pending = rawInvoke<unknown>("octavius_mds_record_visual_state", { record });
	if (!pending) return Promise.resolve({ accepted: false, reason: "no_shell" });
	return pending.catch((error) => ({
		accepted: false,
		error: error instanceof Error ? error.message : String(error),
	}));
}

// ---------------------------------------------------------------------------
// Global listeners + status poll (browser only)
// ---------------------------------------------------------------------------

export function installMdsListeners(): void {
	if (listenersInstalled) return;
	if (typeof window === "undefined" || typeof document === "undefined") return;
	listenersInstalled = true;
	for (const { dom, kind, capture } of INTERACTION_EVENTS) {
		window.addEventListener(
			dom,
			(event) => {
				if (!active) {
					// Cheap local check only; first interaction triggers a state
					// refresh and is preserved in `pendingFirstInteraction`.
					if (Date.now() - lastStatusRefreshAt < 2000) return;
				}
				const target = event.target;
				const targetDesc = describeTarget(target);
				const subsystem = targetSubsystem(target);
				if (!active) {
					void refreshMdsState();
					const ev = buildInteractionEvent(kind, { target: targetDesc });
					if (ev && !pendingFirstInteraction) {
						ev.fields.subsystem = subsystem;
						pendingFirstInteraction = ev;
					}
					return;
				}
				if (kind === "selection") {
					mdsRecordPoint(subsystem, "selectionchange", { kind: "user_interaction" });
					return;
				}
				noteMdsInteraction(kind, { target: targetDesc });
			},
			{ capture: capture ?? true, passive: true },
		);
	}
	window.addEventListener("pointermove", () => noteMdsPointerMove(), {
		capture: true,
		passive: true,
	});
	window.addEventListener("error", (event) => {
		if (!active) return;
		mdsRecordPoint("fe-bridge", "window_error", {
			kind: "error",
			outcome: "error",
			error_class: "unknown",
			detail: event.message ? event.message.slice(0, 240) : "window error",
		});
	});
	window.addEventListener("unhandledrejection", (event) => {
		if (!active) return;
		const reason = event.reason;
		mdsRecordPoint("fe-bridge", "unhandled_rejection", {
			kind: "error",
			outcome: "error",
			error_class: "unknown",
			detail: (reason instanceof Error ? reason.message : String(reason)).slice(0, 240),
		});
	});
	document.addEventListener("visibilitychange", () => {
		if (document.visibilityState === "visible") void refreshMdsState();
	});
	void refreshMdsState();
	if (statusTimer === null) {
		statusTimer = setInterval(() => {
			if (typeof document !== "undefined" && document.visibilityState !== "visible") return;
			void refreshMdsState();
		}, STATUS_POLL_MS);
	}
}

/** Test helper: reset module state (does not touch Rust). */
export function __resetMdsClientForTests(): void {
	active = false;
	phase = "none";
	sessionId = null;
	effectiveProfile = "none";
	queue = [];
	sentCount = 0;
	droppedCount = 0;
	flushCount = 0;
	flushFailureCount = 0;
	ipcSpanCount = 0;
	clockSynced = false;
	monoOffsetNs = 0;
	if (flushTimer !== null) {
		clearTimeout(flushTimer);
		flushTimer = null;
	}
	if (statusTimer !== null) {
		clearInterval(statusTimer);
		statusTimer = null;
	}
	listenersInstalled = false;
	nextFlushAllowedAt = 0;
	lastPointerMoveSentAt = 0;
	lastStatusRefreshAt = 0;
	pendingFirstInteraction = null;
	refreshInFlight = null;
	currentOperation = null;
	currentDispatchTrace = null;
}

/** Test helper: force active state without IPC. */
export function __setMdsClientStateForTests(state: {
	active: boolean;
	phase?: string;
	sessionId?: string | null;
	effectiveProfile?: string;
}): void {
	active = state.active;
	phase = state.phase ?? (state.active ? "recording" : "none");
	sessionId = state.sessionId ?? null;
	effectiveProfile = state.effectiveProfile ?? "active";
	if (state.active) {
		clockSynced = true;
		monoOffsetNs = 0;
	}
}

export function __setMdsFlushHandlerForTests(
	handler: ((cmd: string, args?: Record<string, unknown>) => Promise<unknown>) | null,
): void {
	testInvokeHandler = handler;
}

// Install listeners as a side effect of importing the client in a browser.
if (typeof window !== "undefined" && typeof document !== "undefined") {
	installMdsListeners();
}
