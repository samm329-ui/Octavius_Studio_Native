import assert from "node:assert/strict";
import { test } from "node:test";
import { EngineStoreClass } from "../src/features/editor/engine/engine-core";


/** F11: subscriptions are reference-counted per listener identity. */

test("F11: unsubscribing one of two identical subscriptions keeps the other live", () => {
	const store = new EngineStoreClass();
	let calls = 0;
	const listener = () => { calls++; };

	const first = store.subscribe(listener);
	store.subscribe(listener);

	store.replaceProjection({ ...store.getState(), name: "changed" });
	assert.equal(calls, 1, "the listener runs once per change, not once per registration");

	first();
	first(); // Releasing one registration twice must be harmless.
	store.replaceProjection({ ...store.getState(), name: "changed" });
	assert.equal(calls, 2, "the second subscription must still be live");
});

test("F11: the last unsubscribe removes the listener", () => {
	const store = new EngineStoreClass();
	let calls = 0;
	const listener = () => { calls++; };

	const first = store.subscribe(listener);
	const second = store.subscribe(listener);
	first();
	second();

	store.replaceProjection({ ...store.getState(), name: "changed" });
	assert.equal(calls, 0);
});

test("F11: skipPlayhead survives until the last subscription is gone", () => {
	const store = new EngineStoreClass();
	let calls = 0;
	const listener = () => { calls++; };

	const first = store.subscribe(listener, { skipPlayhead: true });
	store.subscribe(listener, { skipPlayhead: true });

	store.applyPresentation({ type: "SET_PLAYHEAD", payload: { timeMs: 100 } });
	assert.equal(calls, 0, "playhead-only change is skipped");

	first();
	store.applyPresentation({ type: "SET_PLAYHEAD", payload: { timeMs: 200 } });
	assert.equal(calls, 0, "still skipped while the second subscription lives");
});
