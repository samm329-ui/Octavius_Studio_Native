import assert from "node:assert/strict";
import { test } from "node:test";
import { planCaptionFileNative, type CaptionFilePlanRequest } from "../src/features/editor/bridge/native-caption-file-client";
import type { invokeNative } from "../src/features/editor/bridge/native-invoke";
import { nativeCaptionPlan, nativeCaptionTest } from "./native-caption-plan-fixture";

const cues = [{ startMs: 500, endMs: 1500, text: "First caption" }, { startMs: 2000, endMs: 3000, text: "Second caption" }];

test("caption file client sends only native planning inputs", async () => {
  const request: CaptionFilePlanRequest = { cues, offsetMs: 0, trackId: null, sourceName: "subs.srt", format: "srt", fontSize: 32, fontFamily: "Inter", fontUrl: "", scale: 1 };
  const response = { fence: { epoch: "epoch", revision: 3 }, plan: { commands: [], clipIds: [], specs: [], warnings: [] } };
  const invoke = ((command: string, args: Record<string, unknown>) => {
    assert.equal(command, "octavius_caption_file_plan");
    assert.deepEqual(args, { request });
    return Promise.resolve(response);
  }) as typeof invokeNative;
  assert.deepEqual(await planCaptionFileNative(request, invoke), response);
  await assert.rejects(planCaptionFileNative(request, (() => null) as typeof invokeNative), /unavailable/);
});

test("caption file client preserves authored cue identifiers and settings", async () => {
  const request: CaptionFilePlanRequest = {
    cues: [{ startMs: 500, endMs: 1500, text: "Hello", id: "cue-7", settings: "align:start" }],
    offsetMs: 0, trackId: null, sourceName: "subs.vtt", format: "vtt",
    fontSize: 32, fontFamily: "Inter", fontUrl: "", scale: 1,
  };
  const invoke = ((command: string, args: Record<string, unknown>) => {
    assert.equal(command, "octavius_caption_file_plan");
    assert.deepEqual(args, { request });
    return Promise.resolve({ fence: { epoch: "epoch", revision: 1 }, plan: {} });
  }) as typeof invokeNative;
  await planCaptionFileNative(request, invoke);
});

nativeCaptionTest("native plan creates one track and one clip per caption", () => {
  const plan = nativeCaptionPlan(cues);
  assert.deepEqual(plan.commands.map(c => c.type), ["ADD_TRACK", "ADD_CLIP", "ADD_CLIP"]);
  assert.equal(plan.clipIds.length, 2);
  for (const command of plan.commands) {
    if (command.type !== "ADD_CLIP") continue;
    const effects = command.payload.clip.details.effects as { stroke: unknown };
    assert.deepEqual(effects.stroke, { enabled: true, layers: [{ color: "#000000", width: 2, opacity: 1 }] });
    assert.equal(command.payload.clip.details.borderWidth, undefined);
  }
});
