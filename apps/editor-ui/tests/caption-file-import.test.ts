import assert from "node:assert/strict";
import { test } from "node:test";
import {
  detectCaptionFormat,
  parseCaptionFile,
  parseSrt,
  parseTimestamp,
  parseVtt,
} from "./fixtures/caption-file-import-reference";

test("timestamp: hours optional, comma or dot, 1-3 fraction digits", () => {
  assert.equal(parseTimestamp("00:00:01,500"), 1500);
  assert.equal(parseTimestamp("00:01.25"), 1250);
  assert.equal(parseTimestamp("01:02:03.004"), 3_723_004);
  assert.equal(parseTimestamp("00:61:00,000"), null);
  assert.equal(parseTimestamp("nope"), null);
});

test("srt: index, comma times, multiline text", () => {
  const r = parseSrt("1\n00:00:01,000 --> 00:00:02,500\nHello\nworld\n\n2\n00:00:03,000 --> 00:00:04,000\nSecond\n");
  assert.equal(r.format, "srt");
  assert.equal(r.cues.length, 2);
  assert.deepEqual({ startMs: r.cues[0].startMs, endMs: r.cues[0].endMs, text: r.cues[0].text }, { startMs: 1000, endMs: 2500, text: "Hello\nworld" });
  assert.equal(r.warnings.length, 0);
});

test("srt: no index, BOM and CRLF are tolerated", () => {
  const r = parseSrt("\uFEFF00:00:00.500 --> 00:00:01.000\r\nHi\r\n");
  assert.equal(r.cues.length, 1);
  assert.equal(r.cues[0].startMs, 500);
  assert.equal(r.cues[0].text, "Hi");
});

test("vtt: header, NOTE block skipped, cue settings preserved", () => {
  const r = parseVtt("WEBVTT\n\nNOTE this is a comment\n\ncue-1\n00:00:01.000 --> 00:00:02.000 line:90% align:start\nHello\n");
  assert.equal(r.format, "vtt");
  assert.equal(r.cues.length, 1);
  assert.equal(r.cues[0].id, "cue-1");
  assert.equal(r.cues[0].settings, "line:90% align:start");
  assert.equal(r.warnings.length, 0);
});

test("invalid timestamp is skipped with a warning, valid cues survive", () => {
  const r = parseSrt("1\nbad --> 00:00:02,000\nX\n\n2\n00:00:03,000 --> 00:00:04,000\nY\n");
  assert.equal(r.cues.length, 1);
  assert.equal(r.cues[0].text, "Y");
  assert.equal(r.warnings.length, 1);
});

test("end <= start is clamped to 1 ms and warned, never dropped", () => {
  const r = parseSrt("1\n00:00:05,000 --> 00:00:05,000\nX\n");
  assert.equal(r.cues.length, 1);
  assert.equal(r.cues[0].endMs, 5001);
  assert.equal(r.warnings.length, 1);
});

test("detection and empty input", () => {
  assert.equal(detectCaptionFormat("WEBVTT\n\n"), "vtt");
  assert.equal(detectCaptionFormat("1\n00:00:01,000 --> 00:00:02,000\nx"), "srt");
  assert.equal(detectCaptionFormat("hello"), null);
  assert.deepEqual(parseCaptionFile("hello"), { format: "srt", cues: [], warnings: ["unrecognized caption file"] });
});

test("timestamp: fractions are right-padded, negatives rejected, large values exact", () => {
  assert.equal(parseTimestamp("00:00:01,5"), 1500);
  assert.equal(parseTimestamp("00:00:01,05"), 1050);
  assert.equal(parseTimestamp("00:00:01,005"), 1005);
  assert.equal(parseTimestamp("-00:00:01,000"), null);
  assert.equal(parseTimestamp("9999:59:59.999"), 35_999_999_999);
});

test("metadata stays attached to the surviving cue when an earlier block is skipped", () => {
  const r = parseVtt("WEBVTT\n\n00:00:00.000 --> nope\nbad\n\ncue-7\n00:00:01.000 --> 00:00:02.000 align:end\nGood\n");
  assert.equal(r.cues.length, 1);
  assert.equal(r.cues[0].id, "cue-7");
  assert.equal(r.cues[0].settings, "align:end");
  assert.equal(r.cues[0].text, "Good");
  assert.equal(r.warnings.length, 1);
});

test("incomplete block: timing without text yields an empty-text cue, not a crash", () => {
  const r = parseSrt("1\n00:00:01,000 --> 00:00:02,000\n");
  assert.equal(r.cues.length, 1);
  assert.equal(r.cues[0].text, "");
});

test("srt: adjacent cues without a blank separator split at the numeric index", () => {
  const r = parseSrt("1\n00:00:01,000 --> 00:00:02,000\nA\n2\n00:00:03,000 --> 00:00:04,000\nB\n");
  assert.equal(r.cues.length, 2);
  assert.equal(r.cues[0].text, "A");
  assert.equal(r.cues[1].text, "B");
  assert.equal(r.cues[1].startMs, 3000);
});

