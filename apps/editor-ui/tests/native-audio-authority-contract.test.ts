/**
 * tests/native-audio-authority-contract.test.ts
 *
 * Native audio authority: in the shell a clip with `nativePath` is natively
 * playable, and an asset-protocol `src` is just the webview alias of that
 * same file — one engine, one file — so it must never stand the native sink
 * down. Only a genuinely web-playable second source (`blob:`, `objectUrl`,
 * `previewUrl`, remote `http(s):`, …) alongside a native path counts as
 * independent web metadata. Desktop playback remains native in either case.
 *
 * THE CONTRACT:
 *   - extracted companion (asset-alias src + nativePath, video muted) →
 *     NOT double-covered → the native sink drives;
 *   - a blob src alongside nativePath is reported as independent metadata
 *     without disabling native playback for the whole timeline.
 *
 * RUN: node --import tsx --test tests/native-audio-authority-contract.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";

import { engineStore } from "../src/features/editor/engine/engine-core";
import { addClip, deleteClips } from "../src/features/editor/engine/commands";
import {
	__resetNativeAudioDriverForTests,
	driveNativeAudio,
	hasDoubleCoveredClips,
	installNativeAudioDriver,
} from "../src/features/editor/player/native-audio-driver";

const trackId = Object.keys(engineStore.getState().tracks)[0] ?? "v1";

let seq = 0;
function seedClip(details: Record<string, unknown>): string {
	const id = `authority_${Date.now()}_${seq++}`;
	engineStore.dispatch(
		addClip(
			{
				id,
				type: "audio",
				trackId,
				name: id,
				display: { from: 0, to: 5000 },
				trim: { from: 0, to: 5000 },
				transform: {
					x: 0, y: 0, scaleX: 1, scaleY: 1,
					rotate: 0, opacity: 1, flipX: false, flipY: false,
					anchorX: 0.5, anchorY: 0.5,
				},
				details,
				appliedEffects: [],
				effectIds: [],
				keyframeIds: [],
			} as never,
			trackId,
		),
	);
	return id;
}

function cleanup(ids: string[]): void {
	engineStore.dispatch(deleteClips(ids));
}

test("extracted companion (asset src + nativePath) is native-authoritative", () => {
	const id = seedClip({
		src: "http://asset.localhost/C%3A%5Cproj%5Cassets%5Ctake.wav",
		nativePath: "C:\\proj\\assets\\take.wav",
		volume: 100,
		audioSourceType: "extracted",
	});
	try {
		assert.equal(
			hasDoubleCoveredClips(),
			false,
			"an asset-protocol src is the same file, not a second engine",
		);
	} finally {
		cleanup([id]);
	}
});

test("asset alias on any host form is the same file, not a second engine", () => {
	const ids = [
		seedClip({
			src: "https://asset.localhost/C%3A%5Cproj%5Cassets%5Ca.wav",
			nativePath: "C:\\proj\\assets\\a.wav",
		}),
		seedClip({
			src: "asset://localhost/proj/assets/b.wav",
			nativePath: "/proj/assets/b.wav",
		}),
	];
	try {
		assert.equal(hasDoubleCoveredClips(), false);
	} finally {
		cleanup(ids);
	}
});

test("a true second source (blob + nativePath) is still double coverage", () => {
	const id = seedClip({
		src: "blob:http://localhost/abc-def",
		nativePath: "C:\\proj\\assets\\take.wav",
	});
	try {
		assert.equal(
			hasDoubleCoveredClips(),
			true,
			"a web-playable src next to a native path is diagnostic metadata",
		);
	} finally {
		cleanup([id]);
	}
});

test("asset aliases in preview and object URLs do not imply a second source", () => {
	const id = seedClip({
		objectUrl: "http://asset.localhost/C%3A%5Cproj%5Ctake.wav",
		previewUrl: "asset://localhost/proj/take.wav",
		nativePath: "C:\\proj\\take.wav",
	});
	try {
		assert.equal(hasDoubleCoveredClips(), false);
	} finally {
		cleanup([id]);
	}
});

test("web metadata on one clip cannot silence native playback for the timeline", async () => {
	const id = seedClip({ src: "blob:http://localhost/x", nativePath: "C:\\proj\\take.wav" });
	const global = globalThis as unknown as { window?: unknown };
	const previous = global.window;
	const calls: string[] = [];
	global.window = {
		__TAURI_INTERNALS__: {
			invoke: async (command: string) => {
				calls.push(command);
				return command === "octavius_audio_session_create" ? { active: true } : null;
			},
			transformCallback: () => 0,
			unregisterCallback: () => {},
		},
	};
	__resetNativeAudioDriverForTests();
	const teardown = installNativeAudioDriver();
	try {
		assert.equal(await driveNativeAudio({ type: "play" }), true);
		assert.ok(calls.includes("octavius_audio_session_create"));
		assert.ok(calls.includes("octavius_audio_session_play"));
	} finally {
		teardown();
		if (previous === undefined) delete global.window;
		else global.window = previous;
		cleanup([id]);
	}
});

test("objectUrl/previewUrl next to a native path are still double coverage", () => {
	const ids = [
		seedClip({ objectUrl: "blob:http://localhost/x", nativePath: "C:\\a.wav" }),
	];
	try {
		assert.equal(hasDoubleCoveredClips(), true);
	} finally {
		cleanup(ids);
	}
	const ids2 = [
		seedClip({ previewUrl: "https://cdn.example.com/a.mp3", nativePath: "C:\\a.wav" }),
	];
	try {
		assert.equal(hasDoubleCoveredClips(), true);
	} finally {
		cleanup(ids2);
	}
});
