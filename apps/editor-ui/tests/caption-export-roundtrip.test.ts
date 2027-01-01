import assert from "node:assert/strict";
import { test } from "node:test";
import { buildSrt, formatSrtTime } from "@octavius/connector";
import type { ExportClip, ExportSnapshot } from "@octavius/connector";
import { parseSrt } from "../src/features/editor/captions/caption-file-import";
import { parseCaptionFile } from "../src/features/editor/captions/caption-file-import";
import { nativeCaptionPlan, nativeCaptionTest } from "./native-caption-plan-fixture";

/**
 * Round-trip compatibility: the real connector SRT writer (the same entry the
 * app imports) → the caption file parser. No handwritten SRT approximation.
 */

function captionClip(
  id: string,
  from: number,
  to: number,
  details: Record<string, unknown> = {},
  name = id,
): ExportClip {
  return {
    id,
    type: "caption",
    trackId: "T1",
    name,
    display: { from, to },
    trim: { from: 0, to: to - from },
    transform: {
      x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1,
      flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5,
    },
    details,
    appliedEffects: [],
    keyframeIds: [],
  };
}

function snapshot(clips: ExportClip[], fps = 30): ExportSnapshot {
  return {
    version: 2,
    evaluatorVersion: 1,
    sceneRevision: 1,
    id: "p1",
    name: "Roundtrip",
    fps,
    width: 1920,
    height: 1080,
    durationMs: 60_000,
    startFrame: 0,
    endFrame: 1800,
    totalFrames: 1800,
    background: { type: "color", value: "#000" },
    tracks: [{
      id: "T1", type: "caption", group: "subtitle", name: "Subs",
      order: 0, locked: false, muted: false, hidden: false, clipIds: clips.map((c) => c.id),
    }],
    clips,
    transitions: [],
    keyframesByClip: {},
    fonts: [],
    globalGrading: { enabled: false, params: {} },
  };
}

test("round trip: order, timing, multiline text, unicode and punctuation survive", () => {
  const snap = snapshot([
    captionClip("CAP2", 2000, 3000, { text: "Second caption" }),
    captionClip("CAP1", 500, 1500, { text: "First caption" }),
    captionClip("CAP3", 3100, 4200, { text: "Ligne un\nDeuxième ligne" }),
    captionClip("CAP4", 4300, 5000, { text: "Café — déjà vu: «é» !?" }),
  ]);

  const parsed = parseSrt(buildSrt(snap));

  assert.equal(parsed.warnings.length, 0);
  assert.deepEqual(
    parsed.cues.map((c) => [c.startMs, c.endMs, c.text]),
    [
      [500, 1500, "First caption"],
      [2000, 3000, "Second caption"],
      [3100, 4200, "Ligne un\nDeuxième ligne"],
      [4300, 5000, "Café — déjà vu: «é» !?"],
    ],
  );
});

test("round trip: overlapping captions keep their authored timing", () => {
  const snap = snapshot([
    captionClip("A", 0, 1000, { text: "A" }),
    captionClip("B", 900, 1800, { text: "B" }),
  ]);

  const parsed = parseSrt(buildSrt(snap));

  assert.equal(parsed.warnings.length, 0);
  assert.deepEqual(parsed.cues.map((c) => [c.startMs, c.endMs]), [[0, 1000], [900, 1800]]);
});

test("round trip: empty text falls back to the clip name, words are joined", () => {
  const snap = snapshot([
    captionClip("CAP1", 0, 1000, {}, "Untitled caption"),
    captionClip("CAP2", 1100, 2000, { words: [{ word: "Hello" }, { word: "world" }] }),
  ]);

  const parsed = parseSrt(buildSrt(snap));

  assert.deepEqual(parsed.cues.map((c) => c.text), ["Untitled caption", "Hello world"]);
});

test("round trip: multi-hour timestamps are exact", () => {
  const snap = snapshot([captionClip("CAP1", 3_723_004, 3_725_000, { text: "Late" })]);

  const parsed = parseSrt(buildSrt(snap));

  assert.equal(parsed.cues[0].startMs, 3_723_004);
  assert.equal(parsed.cues[0].endMs, 3_725_000);
});

test("round trip: fractional NTSC frame times stay within 1 ms", () => {
  // frame 1990 at 23.976 fps → 82 999.666… ms: the fractional part rounds the
  // millisecond field up, which must carry into seconds rather than emit ,1000.
  const from = (1990 / 23.976) * 1000;
  const to = 85_000;
  const snap = snapshot([captionClip("CAP1", from, to, { text: "NTSC" })], 23.976);

  const srt = buildSrt(snap);
  const parsed = parseSrt(srt);

  assert.equal(parsed.warnings.length, 0, `invalid timestamp emitted:\n${srt}`);
  assert.equal(parsed.cues.length, 1);
  assert.ok(Math.abs(parsed.cues[0].startMs - from) <= 1, `${parsed.cues[0].startMs} vs ${from}`);
  assert.equal(parsed.cues[0].endMs, to);
});

test("writer: millisecond rounding carries instead of emitting ,1000", () => {
  assert.equal(formatSrtTime(999.7), "00:00:01,000");
  assert.equal(formatSrtTime(82_999.666), "00:01:23,000");
  assert.equal(formatSrtTime(3_599_999.6), "01:00:00,000");
  assert.equal(formatSrtTime(59_999), "00:00:59,999");
});

test("round trip: no caption clips yields empty SRT and no cues", () => {
  const srt = buildSrt(snapshot([]));
  assert.equal(srt, "");
  assert.equal(parseSrt(srt).cues.length, 0);
});

nativeCaptionTest("planned import clips → export → parse preserves text and timing", () => {
  const parsed = parseCaptionFile(
    "1\n00:00:01,000 --> 00:00:02,500\nHello\nworld\n\n2\n00:00:03,000 --> 00:00:04,000\nSecond\n",
  );
  const plan = nativeCaptionPlan(parsed.cues, { sourceName: "in.srt" });

  // The native engine owns command execution. This test checks the
  // planned clip payloads and the export format independently of that engine.
  const clips = plan.commands.flatMap((command) => {
    if (command.type !== "ADD_CLIP") return [];
    const c = command.payload.clip;
    return {
      id: c.id,
      type: "caption",
      trackId: c.trackId,
      name: c.name,
      display: c.display,
      trim: c.trim,
      transform: c.transform,
      details: c.details,
      appliedEffects: [],
      keyframeIds: [],
    } as ExportClip;
  });

  const exported = parseSrt(buildSrt(snapshot(clips)));
  assert.equal(exported.warnings.length, 0);
  assert.deepEqual(
    exported.cues.map((c) => [c.startMs, c.endMs, c.text]),
    [
      [1000, 2500, "Hello\nworld"],
      [3000, 4000, "Second"],
    ],
  );
});
