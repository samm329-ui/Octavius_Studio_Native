import test from "node:test";
import assert from "node:assert/strict";
import { pcmWaveformTile, sampleWaveformEnvelopes, type WaveformTile } from "../src/features/editor/timeline/items/waveform-envelope";

const bucket = (min: number, max: number) => ({
  min, max, peak: Math.max(Math.abs(min), Math.abs(max)), rms: 0.2,
});

test("split views preserve signed source extrema and reverse in source order", () => {
  const tile: WaveformTile = { startSec: 10, endSec: 14, secondsPerBucket: 1,
    buckets: [bucket(-0.9, 0.1), bucket(-0.2, 0.7), bucket(-0.1, 0.3), bucket(-0.8, 0.2)] };
  const all = sampleWaveformEnvelopes([tile], 10, 4, 4);
  const left = sampleWaveformEnvelopes([tile], 10, 2, 2);
  const right = sampleWaveformEnvelopes([tile], 12, 2, 2);
  assert.deepEqual([...left, ...right], all);
  assert.deepEqual(sampleWaveformEnvelopes([tile], 10, 4, 4, true), [...all].reverse());
  assert.equal(all[0]?.min, -0.9);
  assert.equal(all[0]?.max, 0.1);
});

test("zoom preserves transients, partial tiles and short final buckets", () => {
  const tile: WaveformTile = { startSec: 0, endSec: 2.5, secondsPerBucket: 1,
    buckets: [bucket(-0.1, 0.1), bucket(-1, 0.2), bucket(-0.3, 0.4)] };
  const coarse = sampleWaveformEnvelopes([tile], 0, 4, 2);
  assert.equal(coarse[0]?.min, -1);
  assert.equal(coarse[1]?.max, 0.4);
  const fine = sampleWaveformEnvelopes([tile], 0, 4, 8);
  assert.equal(fine[4]?.max, 0.4);
  assert.deepEqual(fine.slice(5), [null, null, null]);
});

test("PCM fallback retains independent stereo peaks without downmix cancellation", () => {
  const tile = pcmWaveformTile([new Float32Array([0.8, -0.1, 0.2, 0]), new Float32Array([-0.8, 0.1, -0.2, 0])], 4, 0, 1, 2)!;
  assert.ok(Math.abs(tile.buckets[0].min + 0.8) < 1e-6);
  assert.ok(Math.abs(tile.buckets[0].max - 0.8) < 1e-6);
  assert.ok(tile.channelBuckets![0][0].max > 0.79);
  assert.ok(tile.channelBuckets![1][0].min < -0.79);
});
