import assert from "node:assert/strict";
import { nativeCaptionPlan, nativeCaptionTest } from "./native-caption-plan-fixture";

const cue = (startMs: number, endMs: number, text: string) => ({ startMs, endMs, text });

nativeCaptionTest("native import orders cues and preserves authored text", () => {
  const { specs } = nativeCaptionPlan([cue(2000, 3000, "second"), cue(0, 1000, "first")]);
  assert.deepEqual(specs.map(c => [c.from, c.to, c.text]), [[0, 1000, "first"], [2000, 3000, "second"]]);
  assert.ok(specs.every(c => c.wordTimingSource === "synthetic"));
});

nativeCaptionTest("native import resolves overlaps and preserves short cues", () => {
  const { specs } = nativeCaptionPlan([cue(0, 1000, "a"), cue(900, 1800, "b"), cue(2000, 2050, "blink")]);
  assert.deepEqual(specs.map(c => [c.from, c.to]), [[0, 900], [900, 1800], [2000, 2050]]);
});

nativeCaptionTest("native import shifts cues that cannot be trimmed", () => {
  const { specs } = nativeCaptionPlan([cue(0, 1000, "a"), cue(0, 500, "b")]);
  assert.deepEqual(specs.map(c => [c.from, c.to]), [[0, 500], [500, 1500]]);
});

nativeCaptionTest("native import offsets and filters invalid cues", () => {
  const { specs, warnings } = nativeCaptionPlan([cue(100, 500, "x"), cue(100, 100, "zero"), cue(0, 200, "   ")], { offsetMs: -200 });
  assert.deepEqual(specs.map(c => [c.from, c.to, c.text]), [[0, 300, "x"]]);
  assert.equal(warnings.length, 2);
});

nativeCaptionTest("native synthetic words stay ordered inside the cue", () => {
  const [caption] = nativeCaptionPlan([cue(1000, 2000, "one two three")]).specs;
  assert.equal(caption.words.length, 3);
  assert.equal(caption.words[0].start, caption.from);
  assert.equal(caption.words.at(-1)?.end, caption.to);
  for (let i = 0; i < caption.words.length; i++) {
    const word = caption.words[i];
    assert.ok(word.start >= caption.from && word.end <= caption.to && word.end > word.start);
    if (i) assert.ok(word.start >= caption.words[i - 1].end);
  }
});
