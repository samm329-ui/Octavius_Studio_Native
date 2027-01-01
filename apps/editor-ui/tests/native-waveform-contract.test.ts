import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, resolve } from "node:path";
import { createNativeWaveformClient, type NativeInvoke } from "../src/features/editor/bridge/native-waveform-client";

const here = dirname(fileURLToPath(import.meta.url));

test("waveform analysis requests a source window and stream", async () => {
  const calls: unknown[] = [];
  const invoke: NativeInvoke = <T>(command: string, args?: Record<string, unknown>) => {
    calls.push({ command, args });
    return Promise.resolve({ cache: "hit" } as T);
  };
  const client = createNativeWaveformClient(invoke);
  const result = await client.readWaveformPeaks({
    nativePath: "take.wav", startSec: 2, durationSec: 3, buckets: 64,
    assetId: "asset", audioStream: 1,
  });
  assert.equal(result?.cache, "hit");
  assert.deepEqual(calls, [{
    command: "octavius_audio_waveform_peaks",
    args: { nativePath: "take.wav", startSec: 2, durationSec: 3, buckets: 64, assetId: "asset", audioStream: 1 },
  }]);
});

test("waveform analysis is inert off-shell", async () => {
  const client = createNativeWaveformClient(() => null);
  assert.equal(await client.readWaveformPeaks({
    nativePath: "take.wav", startSec: 0, durationSec: 1, buckets: 32,
  }), null);
});

test("the bridge allows compact peaks and binary spectrograms", () => {
  const allow = JSON.parse(readFileSync(resolve(here, "../../../verify/bridge-wiring-allowlist.json"), "utf8"));
  assert.ok(allow.wired.octavius_audio_waveform_peaks);
  assert.ok(allow.wired.octavius_timeline_spectrogram);
  assert.equal(allow.wired.octavius_audio_waveform_bytes, undefined);
});

test("timeline spectrogram tiles request the native command", () => {
  const source = readFileSync(resolve(here, "../src/features/editor/timeline/items/clip-spectrogram.tsx"), "utf8");
  assert.ok(source.includes('"octavius_timeline_spectrogram"'));
});
