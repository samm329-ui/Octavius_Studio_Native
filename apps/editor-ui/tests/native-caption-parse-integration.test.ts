import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { test } from "node:test";
import { parseCaptionFile } from "./fixtures/caption-file-import-reference";
import type { ParsedCaptionFile } from "../src/features/editor/captions/caption-file-import";

const executable = process.env.OCTAVIUS_STORE_PROBE;

test("native caption parser preserves established SRT and VTT behavior", { skip: !executable }, () => {
  const samples = [
    "1\n00:00:01,500 --> 00:00:02,500\nनमस्ते 🎬\nsecond line\n\n2\n00:00:03,000 --> 00:00:04,000\nمرحبا",
    "\uFEFF00:00:00.500 --> 00:00:01.000\r\nHi\r\n",
    "WEBVTT\n\nNOTE comment\nignored\n\ncue-1\n00:01.000 --> 00:02.000 align:start\n日本語",
    "1\nbad --> 00:00:02,000\nX\n\n2\n00:00:03,000 --> 00:00:04,000\nY",
    "1\n00:00:05,000 --> 00:00:05,000\nX",
    "1\n00:00:01,000 --> 00:00:02,000\nA\n2\n00:00:03,000 --> 00:00:04,000\nB",
    "hello",
  ];
  for (const content of samples) {
    const result = spawnSync(executable!, [], {
      input: JSON.stringify({ command: "octavius_caption_file_parse", args: { content } }) + "\n",
      encoding: "utf8", windowsHide: true,
    });
    if (result.error || result.status !== 0) throw result.error ?? new Error(result.stderr);
    const response = JSON.parse(result.stdout.trim()) as { ok: ParsedCaptionFile; error?: unknown };
    assert.equal(response.error, undefined);
    assert.deepEqual(response.ok, parseCaptionFile(content));
  }
});
