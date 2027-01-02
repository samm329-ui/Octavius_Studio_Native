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

import { nativeAiTest } from "./ai-native-fixture";
type NativeStore = Parameters<Parameters<typeof import("./native-store-probe-fixture").withNativeTestStore>[0]>[0];
import assert from "node:assert/strict";

import { engineStore } from "../src/features/editor/engine/engine-core";
import { addClip } from "../src/features/editor/engine/commands";
import {
	__resetNativeAudioDriverForTests,
	driveNativeAudio,
	hasDoubleCoveredClips,
	installNativeAudioDriver,
} from "../src/features/editor/player/native-audio-driver";



let seq = 0;
async function seedClip(store: NativeStore, details: Record<string, unknown>): Promise<string> {
  const trackId = Object.values((await store.project()).tracks).find(t => t.type === "audio")!.id;
	const id = `authority_${Date.now()}_${seq++}`;
	await store.dispatch(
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
	engineStore.replaceProjection(await store.project());
	return id;
}

nativeAiTest("extracted companion (asset src + nativePath) is native-authoritative", async (store) => {
  await seedClip(store, {
    src: "http://asset.localhost/C%3A%5Cproj%5Cassets%5Ctake.wav",
    nativePath: "C:/proj/assets/take.wav",
    volume: 100, audioSourceType: "extracted",
  });
  assert.equal(hasDoubleCoveredClips(), false);
});

nativeAiTest("asset alias on any host form is the same file, not a second engine", async (store) => {
  await seedClip(store, { src: "https://asset.localhost/C%3A%5Cproj%5Ca.wav", nativePath: "C:/proj/a.wav" });
  await seedClip(store, { src: "asset://localhost/proj/b.wav", nativePath: "/proj/b.wav" });
  assert.equal(hasDoubleCoveredClips(), false);
});

nativeAiTest("a true second source (blob + nativePath) is still double coverage", async (store) => {
  await seedClip(store, { src: "blob:http://localhost/abc-def", nativePath: "C:/proj/take.wav" });
  assert.equal(hasDoubleCoveredClips(), true);
});

nativeAiTest("asset aliases in preview and object URLs do not imply a second source", async (store) => {
  await seedClip(store, {
    objectUrl: "http://asset.localhost/C%3A%5Cproj%5Ctake.wav",
    previewUrl: "asset://localhost/proj/take.wav", nativePath: "C:/proj/take.wav",
  });
  assert.equal(hasDoubleCoveredClips(), false);
});

nativeAiTest("web metadata on one clip cannot silence native playback for the timeline", async (store) => {
  await seedClip(store, { src: "blob:http://localhost/x", nativePath: "C:/proj/take.wav" });
  const previous = Object.getOwnPropertyDescriptor(globalThis, "window");
  const calls: string[] = [];
  Object.defineProperty(globalThis, "window", { configurable: true, value: {
    __TAURI_INTERNALS__: {
      invoke: async (command: string) => {
        calls.push(command);
        if (command === "octavius_audio_session_create") return { sessionToken: "test", clipCount: 1, durationMs: 5000 };
        if (command === "octavius_audio_session_play") return "armed";
        return null;
      },
      transformCallback: () => 0,
      unregisterCallback: () => {},
    },
  } });
  __resetNativeAudioDriverForTests();
  const teardown = installNativeAudioDriver();
  try {
    assert.equal(await driveNativeAudio({ type: "play" }), true);
    assert.ok(calls.includes("octavius_audio_session_create"));
    assert.ok(calls.includes("octavius_audio_session_play"));
  } finally {
    teardown();
    if (previous) Object.defineProperty(globalThis, "window", previous);
    else Reflect.deleteProperty(globalThis, "window");
  }
});

nativeAiTest("objectUrl/previewUrl next to a native path are still double coverage", async (store) => {
  await seedClip(store, { objectUrl: "blob:http://localhost/x", nativePath: "C:/a.wav" });
  assert.equal(hasDoubleCoveredClips(), true);
  await seedClip(store, { previewUrl: "https://cdn.example.com/a.mp3", nativePath: "C:/a.wav" });
  assert.equal(hasDoubleCoveredClips(), true);
});
