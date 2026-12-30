/**
 * tests/native-audio-waveform-peaks-contract.test.ts
 *
 * P0 waveform regression: the timeline must never request the whole decoded
 * WAV. It asks Rust for a compact, range-based peak envelope instead, and the
 * literal command stays source-visible for the bridge-wiring gate.
 *
 * RUN: node --import tsx --test tests/native-audio-waveform-peaks-contract.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import {
  createNativeWaveformClient,
  type NativeInvoke,
} from "../src/features/editor/bridge/native-waveform-client";

const HERE = dirname(fileURLToPath(import.meta.url));
const COMPONENT = readFileSync(
  join(
    HERE,
    "..",
    "src",
    "features",
    "editor",
    "timeline",
    "items",
    "audio-waveform.tsx",
  ),
  "utf8",
);

type Call = { command: string; args?: Record<string, unknown> };

function recordingInvoke(
  calls: Call[],
  response: unknown,
): NativeInvoke {
  return <T>(command: string, args?: Record<string, unknown>) => {
    calls.push({ command, args });
    return Promise.resolve(response as T);
  };
}

const peaks = {
  assetId: "asset-1",
  analysisVersion: 1,
  sampleRate: 48000,
  durationSecs: 662.883,
  startSec: 12.0,
  endSec: 14.0,
  level: {
    bucketCount: 2,
    framesPerBucket: 1,
    frames: 96000,
    buckets: [
      { min: -0.5, max: 0.5, peak: 0.5, rms: 0.25 },
      { min: -0.25, max: 0.25, peak: 0.25, rms: 0.125 },
    ],
  },
  cache: "generated",
};

test("readWaveformPeaks issues a literal command with camelCase range args", async () => {
  const calls: Call[] = [];
  const client = createNativeWaveformClient(recordingInvoke(calls, peaks));
  const result = await client.readWaveformPeaks({
    nativePath: "C:\\proj\\assets\\take.wav",
    startSec: 12,
    durationSec: 2,
    buckets: 800,
    assetId: "asset-1",
    audioStream: 1,
  });

  assert.deepEqual(calls, [
    {
      command: "octavius_audio_waveform_peaks",
      args: {
        nativePath: "C:\\proj\\assets\\take.wav",
        startSec: 12,
        durationSec: 2,
        buckets: 800,
        assetId: "asset-1",
        audioStream: 1,
      },
    },
  ]);
  assert.equal(result?.level.buckets.length, 2);
  assert.equal(result?.cache, "generated");
});

test("off-shell the client issues nothing and resolves null", async () => {
  const calls: Call[] = [];
  const client = createNativeWaveformClient(() => null);
  assert.equal(
    await client.readWaveformPeaks({
      nativePath: "take.wav",
      startSec: 0,
      durationSec: 1,
      buckets: 32,
    }),
    null,
  );
  assert.equal(calls.length, 0);
});

test("the timeline requests peaks, not the full WAV bytes", () => {
  assert.match(COMPONENT, /readWaveformPeaks\(/, "component must use native peaks");
  assert.doesNotMatch(
    COMPONENT,
    /readAudioBytes\(/,
    "the waveform component must not request whole-PCM bytes",
  );
  assert.doesNotMatch(
    COMPONENT,
    /base64ToBlob|createObjectURL/,
    "no browser-side PCM decode may remain on this path",
  );
  assert.match(
    COMPONENT,
    /trimStartSec|displayDurationSec|bucketCount/,
    "the request must be range-based for zoom/scroll accuracy",
  );
});

test("a rejected native peaks call propagates to the caller", async () => {
  const client = createNativeWaveformClient(() =>
    Promise.reject(new Error("native refused")),
  );
  await assert.rejects(
    client.readWaveformPeaks({
      nativePath: "take.wav",
      startSec: 0,
      durationSec: 1,
      buckets: 32,
    }),
    /native refused/,
  );
});
