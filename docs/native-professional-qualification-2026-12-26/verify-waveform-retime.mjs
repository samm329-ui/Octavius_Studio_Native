// Exercise the actual envelope sampler with a source impulse.
import { sampleWaveformEnvelopes } from "../../apps/editor-ui/src/features/editor/timeline/items/waveform-envelope.ts";
import assert from "node:assert/strict";

const buckets = Array.from({ length: 1000 }, (_, i) => ({
  min: 0, max: i === 250 ? 1 : 0, peak: i === 250 ? 1 : 0, rms: i === 250 ? 1 : 0,
}));
const tile = { startSec: 0, endSec: 1, secondsPerBucket: 0.001, buckets };
// These are the component's full-clip trim bounds and column count.
const columns = sampleWaveformEnvelopes([tile], 0, 1, 1000);
const shownMs = columns.findIndex(b => b?.peak === 1);
// A linear speed ramp 0→200% over 1000 ms has source(t)=t²/1000.
const expectedMs = Math.sqrt(250 * 1000);
console.log({ shownMs, expectedMs });
assert.equal(shownMs, 250);
assert.equal(expectedMs, 500);
