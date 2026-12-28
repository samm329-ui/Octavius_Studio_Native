/**
 * tests/native-audio-structure-invalidation.test.ts
 *
 * Stage 1: a structural audio edit must silence the old session immediately and
 * a continuous parameter ack must never bless the invalidated session as
 * current. Rapid structural edits coalesce into one replacement derived from the
 * newest plan.
 *
 * RUN: node --import tsx --test tests/native-audio-structure-invalidation.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";

import {
	__resetNativeAudioDriverForTests,
	driveNativeAudio,
	installNativeAudioDriver,
	markNativeAudioSessionCurrent,
	notifyNativeAudioStructure,
} from "../src/features/editor/player/native-audio-driver";
import {
	__resetRevisionMirrorForTests,
	installNativeRevisionMirror,
	type RevisionMirrorDeps,
} from "../src/features/editor/bridge/native-revision-mirror";
import { noteAppliedNativeTransport } from "../src/features/editor/player/native-transport";

function installFakeAudioShell(onCommand: (command: string) => Promise<unknown>) {
	const g = globalThis as unknown as { window?: unknown };
	const previous = g.window;
	g.window = {
		__TAURI_INTERNALS__: {
			invoke: (command: string) => onCommand(command).then((value) =>
				command === "octavius_audio_session_create" && value === null ? { active: true } :
				command === "octavius_audio_session_play" && value === null ? "armed" : value),
			transformCallback: () => 0,
			unregisterCallback: () => {},
		},
	};
	return () => {
		if (previous === undefined) delete g.window;
		else g.window = previous;
	};
}

function transport(playing: boolean) {
	return {
		sequence: 1,
		playing,
		playhead_ms: 1200,
		playback_rate: 1,
		loop_enabled: false,
		loop_in_ms: 0,
		loop_out_ms: 0,
	};
}

/** Install the mirror and return a function that reports a project revision. */
function installRevisionEvents() {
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
	return (audioRevision: number, revision: number) => {
		handlers.get("octavius://project-changed")!({
			revision,
			changed: ["clips"],
			audio_revision: audioRevision,
		});
	};
}

test("a structural edit pauses immediately and a continuous ack cannot revive the old session", async () => {
	__resetNativeAudioDriverForTests();
	const calls: string[] = [];
	const restore = installFakeAudioShell((command) => {
		calls.push(command);
		return Promise.resolve(null);
	});
	const teardown = installNativeAudioDriver();
	try {
		noteAppliedNativeTransport(transport(false));
		const fire = installRevisionEvents();

		await driveNativeAudio({ type: "play" });
		const createsAfterFirstLoad = calls.filter(
			(c) => c === "octavius_audio_session_create",
		).length;
		assert.equal(createsAfterFirstLoad, 1);

		// Structural edit. The editor's project-changed subscriber calls this
		// synchronously with the event's audio watermark.
		fire(1, 1);
		notifyNativeAudioStructure(1);
		assert.ok(
			calls.includes("octavius_audio_session_pause"),
			"the stale mix must be silenced before any rebuild",
		);

		// A late continuous parameter acknowledgement must not mark the paused,
		// structurally stale session current again.
		markNativeAudioSessionCurrent();
		assert.equal(
			await driveNativeAudio({ type: "play" }),
			true,
			"play must still be accepted, by creating the replacement plan",
		);
		assert.equal(
			calls.filter((c) => c === "octavius_audio_session_create").length,
			2,
			"the invalidated session is replaced rather than reused",
		);
	} finally {
		noteAppliedNativeTransport(transport(false));
		teardown();
		restore();
		__resetRevisionMirrorForTests();
		__resetNativeAudioDriverForTests();
	}
});

test("a paused structural edit prepares the next session before Play", async () => {
	__resetNativeAudioDriverForTests();
	const calls: string[] = [];
	const restore = installFakeAudioShell((command) => {
		calls.push(command);
		return Promise.resolve(null);
	});
	const teardown = installNativeAudioDriver();
	try {
		noteAppliedNativeTransport(transport(false));
		const fire = installRevisionEvents();

		fire(1, 1);
		notifyNativeAudioStructure(1);

		const deadline = Date.now() + 1000;
		while (
			!calls.includes("octavius_audio_session_create") &&
			Date.now() < deadline
		) {
			await new Promise((resolve) => setTimeout(resolve, 20));
		}
		assert.equal(
			calls.filter((c) => c === "octavius_audio_session_create").length,
			1,
			"the paused plan is created once, ahead of Play",
		);

		assert.equal(await driveNativeAudio({ type: "play" }), true);
		assert.equal(
			calls.filter((c) => c === "octavius_audio_session_create").length,
			1,
			"Play reuses the warmed session instead of paying the create cost again",
		);
	} finally {
		noteAppliedNativeTransport(transport(false));
		teardown();
		restore();
		__resetRevisionMirrorForTests();
		__resetNativeAudioDriverForTests();
	}
});

test("a structural revision that supersedes an in-flight create still rebuilds", async () => {
	__resetNativeAudioDriverForTests();
	const calls: string[] = [];
	let createCount = 0;
	let releaseFirstCreate!: () => void;
	let signalFirstCreate!: () => void;
	const firstCreate = new Promise<unknown>((resolve) => {
		releaseFirstCreate = () => resolve(null);
	});
	const firstCreateStarted = new Promise<void>((resolve) => {
		signalFirstCreate = resolve;
	});
	const restore = installFakeAudioShell((command) => {
		calls.push(command);
		if (command === "octavius_audio_session_create") {
			createCount += 1;
			if (createCount === 1) {
				signalFirstCreate();
				return firstCreate;
			}
			return Promise.resolve(null);
		}
		return Promise.resolve(null);
	});
	const teardown = installNativeAudioDriver();
	try {
		noteAppliedNativeTransport(transport(true));
		const play = driveNativeAudio({ type: "play" });
		await firstCreateStarted;

		// The edit lands while the first session is still decoding.
		notifyNativeAudioStructure(1);
		releaseFirstCreate();
		await play;

		// The superseded create must settle and the newer structural revision
		// must still produce a replacement, without a manual second play.
		const deadline = Date.now() + 1000;
		while (createCount < 2 && Date.now() < deadline) {
			await new Promise((resolve) => setTimeout(resolve, 20));
		}
		assert.equal(
			createCount,
			2,
			"the newer plan is created after the superseded create settles",
		);
	} finally {
		noteAppliedNativeTransport(transport(false));
		teardown();
		restore();
		__resetRevisionMirrorForTests();
		__resetNativeAudioDriverForTests();
	}
});

test("rapid structural edits coalesce into one newest-plan replacement", async () => {
	__resetNativeAudioDriverForTests();
	const calls: string[] = [];
	const restore = installFakeAudioShell((command) => {
		calls.push(command);
		return Promise.resolve(null);
	});
	const teardown = installNativeAudioDriver();
	try {
		noteAppliedNativeTransport(transport(true));
		const fire = installRevisionEvents();

		// Establish a loaded session at the current watermark.
		await driveNativeAudio({ type: "play" });
		const before = calls.filter(
			(c) => c === "octavius_audio_session_create",
		).length;

		// A drag emits several structural revisions before the debounce closes.
		fire(1, 1);
		notifyNativeAudioStructure(1);
		fire(2, 2);
		notifyNativeAudioStructure(2);
		fire(3, 3);
		notifyNativeAudioStructure(3);

		await new Promise((resolve) => setTimeout(resolve, 180));

		const creates = calls.filter(
			(c) => c === "octavius_audio_session_create",
		).length;
		assert.equal(
			creates,
			before + 1,
			"the newest structural revision creates exactly one replacement",
		);
		assert.ok(
			calls.lastIndexOf("octavius_audio_session_create") >
				calls.lastIndexOf("octavius_audio_session_pause"),
			"the replacement is installed after the stale session was paused",
		);
	} finally {
		noteAppliedNativeTransport(transport(false));
		teardown();
		restore();
		__resetRevisionMirrorForTests();
		__resetNativeAudioDriverForTests();
	}
});
