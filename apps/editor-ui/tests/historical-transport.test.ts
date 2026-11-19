/** Historical preview owns an independent transport; live clock is untouched. */
import assert from "node:assert/strict";
import { test } from "node:test";
import {
  applyHistoricalTransportIntent,
  beginHistoricalTransport,
  endHistoricalTransport,
  getHistoricalTransportSnapshot,
  subscribeHistoricalTransport,
} from "../src/features/editor/player/historical-transport";
import { livePlayheadRef, pushLivePlayhead, flushLivePlayhead } from "../src/features/editor/player/live-playhead";
import { driveNativeAudio } from "../src/features/editor/player/native-audio-driver";
import { setActiveBinding } from "../src/features/editor/player/preview-context";
import { exitHistoricalPreview, requestHistoricalPreview } from "../src/features/editor/history/historical-preview";
import type { HistoricalPreviewBinding } from "../src/features/editor/bridge/native-vcs-client";

test("historical transport is independent of the live playhead", () => {
  const frames: number[] = [];
  const liveBefore = livePlayheadRef.current;
  beginHistoricalTransport(100, 5000, 30, (t) => frames.push(t));
  try {
    const seek = applyHistoricalTransportIntent({ type: "seek", timeMs: 2000 });
    assert.equal(seek?.playhead_ms, 2000);
    assert.equal(seek?.playing, false);
    assert.equal(livePlayheadRef.current, liveBefore);
    assert.deepEqual(frames, [2000]);

    const step = applyHistoricalTransportIntent({ type: "stepFrames", frames: 1 });
    assert.ok(Math.abs((step?.playhead_ms ?? 0) - 2000 - 1000 / 30) < 0.01);
    assert.equal(livePlayheadRef.current, liveBefore);

    const play = applyHistoricalTransportIntent({ type: "play" });
    assert.equal(play?.playing, true);
    applyHistoricalTransportIntent({ type: "pause" });
    const rate = applyHistoricalTransportIntent({ type: "rate", rate: 2 });
    assert.equal(rate?.playback_rate, 2);
  } finally {
    endHistoricalTransport();
  }
  assert.equal(getHistoricalTransportSnapshot(), null);
});

test("preview freezes live audio and live playhead writers", async () => {
  setActiveBinding({ version: 2, context_kind: 1, context_id: 1, generation: 5, revision: 9, timebase_num: 30, timebase_den: 1 });
  const binding: HistoricalPreviewBinding = { version: 2, context_kind: 4, context_id: 77, generation: 1, revision: 1, timebase_num: 30, timebase_den: 1 };
  await requestHistoricalPreview("v04", {
    previewVersion: async () => ({}),
    begin: async () => binding,
    frame: async () => ({}),
    end: async () => true,
    notify: () => {},
    currentPlayheadMs: () => 10,
    workingCommitId: () => "v12",
  });
  const before = livePlayheadRef.current;
  assert.equal(await driveNativeAudio({ type: "play" }), false);
  pushLivePlayhead(9999, { force: true });
  flushLivePlayhead();
  assert.equal(livePlayheadRef.current, before);
  await exitHistoricalPreview({ end: async () => true, notify: () => {} });
});

test("historical transport steps on the exact rational frame grid", () => {
  beginHistoricalTransport(0, 10000, 30000 / 1001, () => {});
  try {
    const step = applyHistoricalTransportIntent({ type: "stepFrames", frames: 1 });
    const expected = 1000 * 1001 / 30000;
    assert.ok(Math.abs((step?.playhead_ms ?? 0) - expected) < 0.0001);
    const back = applyHistoricalTransportIntent({ type: "stepFrames", frames: -1 });
    assert.ok(Math.abs(back?.playhead_ms ?? -1) < 0.0001);
  } finally {
    endHistoricalTransport();
  }
});

test("historical transport subscribers are notified and cleaned up", () => {
  let calls = 0;
  const unsubscribe = subscribeHistoricalTransport(() => { calls++; });
  beginHistoricalTransport(0, 1000, 25, () => {});
  applyHistoricalTransportIntent({ type: "seek", timeMs: 500 });
  endHistoricalTransport();
  unsubscribe();
  assert.ok(calls >= 3);
});
