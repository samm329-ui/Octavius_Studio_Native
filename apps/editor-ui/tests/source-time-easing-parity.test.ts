/**
 * source-time-easing — pin the TS timeRemap structured integration
 * against the committed fixture `rust/export/tests/fixtures/source-time-easing-golden.json`.
 *
 * The fixture was generated from this implementation (16 trapezoid steps/segment).
 * The Rust native integrator is asserted against the same fixture in
 * `rust/export/crates/evaluation/src/clip_eval/source_time_tests.rs`. Together
 * they pin the structured timeRemap path on both sides of the boundary.
 */
import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { computeSourceTimeAtFrame } from "../src/features/editor/engine/keyframe-engine";
import type { KeyframeTrack } from "../src/features/editor/engine/keyframe-engine";

const here = dirname(fileURLToPath(import.meta.url));
const FIXTURE = resolve(here, "../../../rust/export/tests/fixtures/source-time-easing-golden.json");

const fixture = JSON.parse(readFileSync(FIXTURE, "utf8")) as {
  version: number;
  meta: { fps: number; totalFrames: number };
  scenarios: {
    name: string;
    defaultValue: number;
    keyframes: KeyframeTrack["keyframes"];
    expectedSourceMs: number[];
  }[];
};

describe("source-time: TS structured integration matches the shared fixture", () => {
  it("fixture metadata is sane", () => {
    assert.equal(fixture.version, 1);
    assert.equal(fixture.meta.fps, 10);
    assert.ok(fixture.scenarios.length > 0);
  });

  for (const scenario of fixture.scenarios) {
    it(`scenario '${scenario.name}' integrates to the fixture values`, () => {
      const track: KeyframeTrack = {
        property: "timeRemap",
        keyframes: scenario.keyframes,
        defaultValue: scenario.defaultValue,
      };
      for (let f = 0; f < scenario.expectedSourceMs.length; f++) {
        const t = f * (1000 / fixture.meta.fps);
        const got = computeSourceTimeAtFrame(track, t, 16);
        const want = scenario.expectedSourceMs[f];
        assert.ok(
          Math.abs(got - want) <= 1e-6,
          `${scenario.name} frame ${f}: got ${got} fixture ${want}`
        );
      }
    });
  }
});
