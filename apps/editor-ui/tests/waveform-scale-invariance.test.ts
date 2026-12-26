import test from "node:test";
import assert from "node:assert/strict";
import {
  sampleWaveformTiles,
  type WaveformBucket,
  type WaveformTile,
} from "../src/features/editor/timeline/items/waveform-envelope";

function bucket(peak: number): WaveformBucket {
  return { min: -peak, max: peak, peak, rms: peak };
}

function tile(startSec: number, endSec: number, peak: number): WaveformTile {
  return { startSec, endSec, buckets: [bucket(peak)] };
}

test("waveform amplitude keeps an absolute scale instead of normalising a clip window", () => {
  const quiet = sampleWaveformTiles([tile(0, 10, 0.2)], 0, 10, 32);
  assert.ok(quiet.some((value) => value > 0), "the quiet signal must still draw");
  assert.ok(
    quiet.every((value) => value <= 0.2 + 1e-6),
    "a split/window must not rescale the shared material to full height",
  );
});

test("a ramped clip samples its whole source span rather than its shorter display span", () => {
  // Source [10,15) rendered at half speed is 10 s long on the timeline. The
  // whole source span must fill the width; using display length would show
  // only [10,12.5) and stretch it.
  const steps = Array.from({ length: 10 }, (_, i) => bucket(i < 5 ? 0.2 : 0.8));
  const tiles: WaveformTile[] = [{ startSec: 10, endSec: 15, buckets: steps }];
  const samples = sampleWaveformTiles(tiles, 10, 5, 20);
  const drawn = samples.filter((v) => v > 0);
  assert.equal(drawn.length, 10, "every source step must map to a column");
  assert.ok(drawn.slice(0, 5).every((v) => v <= 0.2 + 1e-6));
  assert.ok(drawn.slice(5).every((v) => v >= 0.8 - 1e-6));
});

test("a reversed clip traces the source window from its out point", () => {
  const steps = Array.from({ length: 20 }, (_, i) => bucket(i < 10 ? 0.2 : 0.8));
  const tiles: WaveformTile[] = [{ startSec: 0, endSec: 10, buckets: steps }];
  const forward = sampleWaveformTiles(tiles, 0, 10, 20, false);
  const reversed = sampleWaveformTiles(tiles, 0, 10, 20, true);
  assert.deepEqual(reversed, [...forward].reverse());
  assert.ok(reversed.slice(0, 10).every((v) => v >= 0.8 - 1e-6));
  assert.ok(reversed.slice(10).every((v) => v <= 0.2 + 1e-6));
});

test("splitting a clip preserves the shared waveform shape and scale", () => {
  const tiles = [tile(0, 5, 0.2), tile(5, 10, 0.8)];
  const whole = sampleWaveformTiles(tiles, 0, 10, 100);
  const firstHalf = sampleWaveformTiles(tiles, 0, 5, 50);
  const secondHalf = sampleWaveformTiles(tiles, 5, 5, 50);
  assert.equal(firstHalf.length, 50);
  assert.equal(secondHalf.length, 50);
  assert.deepEqual(
    [...firstHalf, ...secondHalf],
    whole,
    "the two split views must reproduce the unsplit sample-for-sample",
  );
});
