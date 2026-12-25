import test from "node:test";
import assert from "node:assert/strict";
import {
	__resetMdsClientForTests,
	__setMdsClientStateForTests,
	__setMdsFlushHandlerForTests,
	currentMdsDispatchTrace,
	estimatePayloadBytes,
	flushMdsEvents,
	isMdsActive,
	mdsBeginOperation,
	mdsClientStats,
	mdsRecordPoint,
	noteMdsInteraction,
	refreshMdsState,
	withMdsDispatchTrace,
	withMdsOperation,
} from "../src/features/editor/bridge/mds-client";

function installCapture(responder?: (cmd: string, args?: Record<string, unknown>) => Promise<unknown> | undefined) {
	const calls: Array<{ cmd: string; args?: Record<string, unknown> }> = [];
	__setMdsFlushHandlerForTests(async (cmd, args) => {
		calls.push({ cmd, args });
		const custom = responder?.(cmd, args);
		if (custom) return custom;
		if (cmd === "octavius_mds_record_events") return { accepted: (args?.events as unknown[])?.length ?? 0, rejected: 0 };
		if (cmd === "octavius_mds_record_interaction") return { meaningful: true, accepted: true };
		if (cmd === "octavius_mds_clock_sync") return { mds_mono_ns: 1_000_000_000, wall_ms: 1, active: true };
		if (cmd === "octavius_mds_status") return { phase: "recording", active: true, session_id: "s1", effective_profile: "active" };
		return {};
	});
	return calls;
}

test("inactive client is a cheap no-op", async () => {
	__resetMdsClientForTests();
	__setMdsFlushHandlerForTests(null);
	assert.equal(isMdsActive(), false);
	assert.equal(mdsBeginOperation("fe-bridge", "op"), null);
	let ran = false;
	const out = withMdsOperation("fe-bridge", "op", {}, () => {
		ran = true;
		return 7;
	});
	assert.equal(ran, true);
	assert.equal(out, 7);
	mdsRecordPoint("fe-bridge", "point");
	assert.equal(mdsClientStats().queued, 0);
	assert.equal(mdsClientStats().sent, 0);
	await flushMdsEvents();
	assert.equal(mdsClientStats().flushes, 0);
});

test("active client batches typed events with trace/span ids and durations", async () => {
	__resetMdsClientForTests();
	const calls = installCapture();
	__setMdsClientStateForTests({ active: true, sessionId: "s-test" });
	const handle = withMdsOperation(
		"fe-bridge",
		"preset_apply",
		{ input_id: "preset:bold-pop", detail: "effective_params={}" },
		(op) => {
			assert.ok(op);
			assert.ok(op!.traceId >= 4_000_000_000);
			mdsRecordPoint("fe-bridge", "dispatch:UPDATE_DETAILS", { kind: "command", input_id: "cmd:UPDATE_DETAILS" });
		},
	);
	assert.equal(handle, undefined);
	assert.ok(mdsClientStats().queued >= 2);
	await flushMdsEvents();
	assert.equal(mdsClientStats().flushes, 1);
	const flushCall = calls.find((c) => c.cmd === "octavius_mds_record_events");
	assert.ok(flushCall, "record_events must be called");
	const events = flushCall!.args?.events as Array<Record<string, unknown>>;
	assert.equal(events.length, 2);
	const span = events.find((e) => e.op === "preset_apply")!;
	assert.equal(span.kind, "span");
	assert.equal(span.subsystem, "fe-bridge");
	assert.ok(typeof span.trace_id === "number");
	assert.ok(typeof span.span_id === "number");
	assert.equal(span.parent_span_id, 0);
	assert.ok(typeof span.start_mono_ns === "number");
	assert.ok(typeof span.end_mono_ns === "number");
	assert.ok((span.duration_ns as number) >= 0);
	assert.equal(span.input_id, "preset:bold-pop");
	const point = events.find((e) => e.op === "dispatch:UPDATE_DETAILS")!;
	assert.equal(point.kind, "command");
	assert.equal(point.trace_id, span.trace_id);
});

test("nested operation + dispatch share one trace id", async () => {
	__resetMdsClientForTests();
	const calls = installCapture();
	__setMdsClientStateForTests({ active: true });
	let outerTrace = 0;
	let outerSpan = 0;
	const capturedTraces: Array<{ traceId: number; parentSpanId: number } | null> = [];
	await withMdsOperation("ui-panels", "preset_select", { input_id: "preset:x" }, async (op) => {
		assert.ok(op);
		outerTrace = op!.traceId;
		outerSpan = op!.spanId;
		await withMdsDispatchTrace("UPDATE_DETAILS", () => {
			capturedTraces.push(currentMdsDispatchTrace());
			return Promise.resolve(true);
		});
	});
	const dispatchTrace = capturedTraces[0];
	assert.ok(dispatchTrace);
	assert.equal(dispatchTrace!.traceId, outerTrace);
	await flushMdsEvents();
	const flushCall = calls.find((c) => c.cmd === "octavius_mds_record_events");
	const events = (flushCall?.args?.events as Array<Record<string, unknown>>) ?? [];
	const cmd = events.find((e) => e.op === "dispatch:UPDATE_DETAILS");
	assert.ok(cmd, "command span must be emitted");
	assert.equal(cmd!.trace_id, outerTrace);
	assert.equal(cmd!.parent_span_id, outerSpan);
	assert.equal(cmd!.outcome, "ok");
	// The Rust dispatch span / IPC span created inside the dispatch call are
	// children of the frontend dispatch span, on the same trace.
	assert.equal(dispatchTrace!.parentSpanId, cmd!.span_id);
});

test("queue is bounded and reports dropped events under backoff", async () => {
	__resetMdsClientForTests();
	installCapture((cmd) => {
		if (cmd === "octavius_mds_record_events") return Promise.reject(new Error("ipc down"));
		return undefined;
	});
	__setMdsClientStateForTests({ active: true });
	mdsRecordPoint("fe-bridge", "seed");
	await flushMdsEvents();
	assert.equal(mdsClientStats().flushFailures, 1);
	for (let i = 0; i < 1100; i += 1) {
		mdsRecordPoint("fe-bridge", `burst-${i}`);
	}
	const stats = mdsClientStats();
	assert.equal(stats.queued, 1024);
	assert.ok(stats.dropped >= 76, `dropped=${stats.dropped}`);
});

test("first interaction before active is preserved across state refresh", async () => {
	__resetMdsClientForTests();
	const calls = installCapture();
	// Session was started from the terminal: frontend does not know yet.
	noteMdsInteraction("click", { target: "preset:kinetic", extra: "preset_id=kinetic" });
	await refreshMdsState();
	assert.equal(isMdsActive(), true);
	await flushMdsEvents();
	const flushCall = calls.find((c) => c.cmd === "octavius_mds_record_events");
	assert.ok(flushCall, "pending interaction must be flushed once active");
	const events = flushCall!.args?.events as Array<Record<string, unknown>>;
	assert.ok(events.some((e) => e.kind === "user_interaction" && e.op === "click"));
});

test("estimatePayloadBytes bounds large payloads without stringify", () => {
	const big = { command: { type: "X", payload: { data: "a".repeat(2_000_000) } } };
	const bytes = estimatePayloadBytes(big);
	assert.ok(bytes >= 2_000_000);
	assert.ok(bytes <= 1_100_000 + 2_000_000 * 2 + 1000);
	assert.equal(estimatePayloadBytes(null), 0);
	const typed = new Uint8Array(1024);
	assert.ok(estimatePayloadBytes({ typed }) >= 1024);
});
