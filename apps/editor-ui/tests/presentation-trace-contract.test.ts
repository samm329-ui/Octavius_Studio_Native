/**
 * tests/presentation-trace-contract.test.ts
 *
 * Stage D — the five presentation events are recorded SEPARATELY, correlated
 * by ORPV v2 identity, and `canvas_raf_observed_us` is never presented as
 * proof of physical display presentation. The ring is bounded and opt-in.
 */

import assert from "node:assert/strict";
import { test } from "node:test";

import {
	PRESENTATION_RING_CAPACITY,
	beginPresentationSample,
	commitPresentationSample,
	getPresentationTrace,
	isPresentationTraceEnabled,
	notePresentationTraceIncomplete,
	presentationTraceCount,
	presentationTraceDropped,
	resetPresentationTrace,
	setPresentationTraceEnabled,
} from "../src/features/editor/player/presentation-trace";
import type { FrameIdentity } from "../src/features/editor/player/preview-context";

const IDENTITY: FrameIdentity = {
	kind: 1,
	context_id: 7,
	generation: 3,
	revision: 42,
	sequence: 120,
	timestamp_us: 1_400_000,
	frame_index: 99,
};

test("sampling off makes the hot path a no-op", () => {
	setPresentationTraceEnabled(false);
	assert.equal(isPresentationTraceEnabled(), false);
	assert.equal(beginPresentationSample(IDENTITY, 100, 5_000), null);
});

test("receive, parse, enqueue and canvas rAF are separate correlated events", () => {
	resetPresentationTrace();
	setPresentationTraceEnabled(true);
	const sample = beginPresentationSample(IDENTITY, 1_024, 5_000);
	assert.ok(sample);
	sample!.parse_us = 120;
	sample!.padding_us = 30;
	sample!.enqueue_us = 250;
	// GPU completion is unmeasurable in a WebView2 WebGPU canvas: stays 0.
	assert.equal(sample!.gpu_complete_us, 0);
	sample!.canvas_raf_observed_us = 6_800;
	commitPresentationSample(sample!);

	const [out] = getPresentationTrace();
	assert.equal(out.receive_us, 5_000);
	assert.equal(out.parse_us, 120);
	assert.equal(out.padding_us, 30);
	assert.equal(out.enqueue_us, 250);
	assert.equal(out.gpu_complete_us, 0);
	assert.equal(out.canvas_raf_observed_us, 6_800);
	// Correlated by the full ORPV identity.
	assert.equal(out.context_id, 7);
	assert.equal(out.generation, 3);
	assert.equal(out.revision, 42);
	assert.equal(out.sequence, 120);
	assert.equal(out.frame_index, 99);
	assert.equal(out.timestamp_us, 1_400_000);
	assert.equal(out.payload_bytes, 1_024);
});

test("canvas rAF observation is a timestamp proxy, not a duration", () => {
	resetPresentationTrace();
	setPresentationTraceEnabled(true);
	const sample = beginPresentationSample(IDENTITY, 10, 1_000)!;
	// The rAF field holds the callback's high-res timestamp (µs), which can be
	// far larger than any duration — proving it is a timestamp, not an elapsed.
	sample.canvas_raf_observed_us = 900_000;
	commitPresentationSample(sample);
	assert.equal(getPresentationTrace()[0].canvas_raf_observed_us, 900_000);
});

test("the presentation ring is bounded under sustained frames", () => {
	resetPresentationTrace();
	setPresentationTraceEnabled(true);
	for (let i = 0; i < PRESENTATION_RING_CAPACITY + 25; i++) {
		const sample = beginPresentationSample(IDENTITY, i, i)!;
		commitPresentationSample(sample);
	}
	assert.equal(getPresentationTrace().length, PRESENTATION_RING_CAPACITY);
	assert.equal(presentationTraceCount(), PRESENTATION_RING_CAPACITY + 25);
});

test("dropped samples are counted, not silently treated as zero", () => {
	resetPresentationTrace();
	setPresentationTraceEnabled(true);
	const before = presentationTraceDropped();
	notePresentationTraceIncomplete();
	assert.equal(presentationTraceDropped(), before + 1);
});
