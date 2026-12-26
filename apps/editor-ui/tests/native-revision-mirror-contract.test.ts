/**
 * tests/native-revision-mirror-contract.test.ts
 *
 * Lock 3 revision-mirror contract (plan V2 Phase 1 REMAIN): the shell
 * publishes `octavius://project-changed { revision, changed }` after every
 * applied content mutation; the UI subscribes read-only and refreshes its
 * cheap history snapshot (never the whole project per event).
 *
 * THE CONTRACT:
 *   - install subscribes to the literal `octavius://project-changed`;
 *   - each event records the revision and refreshes the history snapshot;
 *   - stale (non-advancing) revisions refresh nothing;
 *   - off-shell install returns null and subscribes to nothing;
 *   - the `changed` slices are recorded verbatim, and a malformed/empty
 *     `changed` degrades to the WHOLE-PROJECT token, never to "nothing".
 *
 * TDD: written BEFORE the mirror exists. Failures prove the gap.
 *
 * RUN: node --import tsx --test tests/native-revision-mirror-contract.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";

import {
	installNativeRevisionMirror,
	getLastSeenAudioRevision,
	getLastSeenNativeRevision,
	getLastSeenChangedSlices,
	lastChangeWasWholeProject,
	lastChangeTouchedSlice,
	WHOLE_PROJECT_SLICE,
	__resetRevisionMirrorForTests,
	type RevisionMirrorDeps,
} from "../src/features/editor/bridge/native-revision-mirror";

test("events advance the revision and refresh the history snapshot", async () => {
	__resetRevisionMirrorForTests();
	let refreshed = 0;
	const handlers = new Map<string, (payload: unknown) => void>();
	const deps: RevisionMirrorDeps = {
		listen: (event, handler) => {
			handlers.set(event, handler as (payload: unknown) => void);
			return () => {
				handlers.delete(event);
			};
		},
		refreshHistory: () => {
			refreshed += 1;
			return Promise.resolve(null);
		},
	};

	const unlisten = installNativeRevisionMirror(deps);
	assert.ok(unlisten, "in-shell install must return a teardown");
	assert.ok(handlers.has("octavius://project-changed"));

	handlers.get("octavius://project-changed")!({ revision: 7, changed: ["clips", "tracks"] });
	await new Promise((r) => setTimeout(r, 0));
	assert.equal(getLastSeenNativeRevision(), 7);
	assert.equal(refreshed, 1);

	// Lock 3: the reported slices are recorded verbatim.
	assert.deepEqual([...getLastSeenChangedSlices()], ["clips", "tracks"]);
	assert.equal(lastChangeWasWholeProject(), false);
	assert.equal(lastChangeTouchedSlice("clips"), true);
	assert.equal(lastChangeTouchedSlice("fonts"), false);

	// A repeat of the same revision is stale: no refresh, no slice change.
	handlers.get("octavius://project-changed")!({ revision: 7, changed: ["fonts"] });
	await new Promise((r) => setTimeout(r, 0));
	assert.equal(refreshed, 1);
	assert.deepEqual([...getLastSeenChangedSlices()], ["clips", "tracks"]);

	unlisten!();
	assert.equal(handlers.size, 0);
	__resetRevisionMirrorForTests();
});

test("a whole-project change makes every slice look touched", async () => {
	__resetRevisionMirrorForTests();
	const handlers = new Map<string, (payload: unknown) => void>();
	const deps: RevisionMirrorDeps = {
		listen: (event, handler) => {
			handlers.set(event, handler as (payload: unknown) => void);
			return () => handlers.delete(event);
		},
		refreshHistory: () => Promise.resolve(null),
	};
	installNativeRevisionMirror(deps);

	handlers.get("octavius://project-changed")!({
		revision: 1,
		changed: [WHOLE_PROJECT_SLICE],
	});
	await new Promise((r) => setTimeout(r, 0));
	assert.equal(lastChangeWasWholeProject(), true);
	assert.equal(lastChangeTouchedSlice("clips"), true, "whole project touches clips");
	assert.equal(lastChangeTouchedSlice("fonts"), true, "whole project touches fonts");
	__resetRevisionMirrorForTests();
});

test("a malformed or empty `changed` degrades to the whole-project token", async () => {
	__resetRevisionMirrorForTests();
	const handlers = new Map<string, (payload: unknown) => void>();
	const deps: RevisionMirrorDeps = {
		listen: (event, handler) => {
			handlers.set(event, handler as (payload: unknown) => void);
			return () => handlers.delete(event);
		},
		refreshHistory: () => Promise.resolve(null),
	};
	installNativeRevisionMirror(deps);
	const fire = (payload: unknown) =>
		handlers.get("octavius://project-changed")!(payload as never);

	// An empty list must NOT be read as "nothing changed" — that would lose
	// data. It widens to the whole-project token instead.
	fire({ revision: 1, changed: [] });
	await new Promise((r) => setTimeout(r, 0));
	assert.equal(lastChangeWasWholeProject(), true);

	fire({ revision: 2, changed: ["", 42, null] });
	await new Promise((r) => setTimeout(r, 0));
	assert.deepEqual([...getLastSeenChangedSlices()], [WHOLE_PROJECT_SLICE]);

	fire({ revision: 3, changed: undefined });
	await new Promise((r) => setTimeout(r, 0));
	assert.deepEqual([...getLastSeenChangedSlices()], [WHOLE_PROJECT_SLICE]);
	__resetRevisionMirrorForTests();
});

test("continuous revisions do not advance the audio structure watermark", async () => {
	__resetRevisionMirrorForTests();
	const handlers = new Map<string, (payload: unknown) => void>();
	const deps: RevisionMirrorDeps = {
		listen: (event, handler) => {
			handlers.set(event, handler as (payload: unknown) => void);
			return () => handlers.delete(event);
		},
		refreshHistory: () => Promise.resolve(null),
	};
	installNativeRevisionMirror(deps);
	const fire = (payload: unknown) =>
		handlers.get("octavius://project-changed")!(payload as never);

	fire({ revision: 1, changed: ["clips"], audio_revision: 1 });
	fire({ revision: 2, changed: ["clips"], audio_revision: 1 });
	await new Promise((r) => setTimeout(r, 0));
	assert.equal(getLastSeenNativeRevision(), 2);
	assert.equal(
		getLastSeenAudioRevision(),
		1,
		"a continuous parameter revision must not move the audio watermark",
	);

	fire({ revision: 3, changed: ["clips"], audio_revision: 2 });
	await new Promise((r) => setTimeout(r, 0));
	assert.equal(getLastSeenAudioRevision(), 2);
	__resetRevisionMirrorForTests();
});

test("off-shell install returns null and subscribes to nothing", () => {
	__resetRevisionMirrorForTests();
	const deps: RevisionMirrorDeps = {
		listen: () => null,
		refreshHistory: () => Promise.resolve(null),
	};
	assert.equal(installNativeRevisionMirror(deps), null);
	assert.equal(getLastSeenNativeRevision(), 0);
	assert.deepEqual([...getLastSeenChangedSlices()], []);
});
