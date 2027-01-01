import { spawnSync } from "node:child_process";
import { test } from "node:test";
import type { CaptionFilePlanRequest, NativeCaptionFilePlan } from "../src/features/editor/bridge/native-caption-file-client";

export const nativeCaptionTest = (name: string, fn: () => void) =>
  test(name, { skip: !process.env.OCTAVIUS_STORE_PROBE }, fn);

export function nativeCaptionPlan(
  cues: CaptionFilePlanRequest["cues"],
  options: Partial<CaptionFilePlanRequest> = {},
): NativeCaptionFilePlan["plan"] {
  const request: CaptionFilePlanRequest = {
    cues, offsetMs: 0, trackId: null, sourceName: "test.srt", format: "srt",
    fontSize: 32, fontFamily: "Inter-Bold", fontUrl: "https://example.invalid/i.woff2", scale: 0.85,
    ...options,
  };
  const result = spawnSync(process.env.OCTAVIUS_STORE_PROBE!, [], {
    input: JSON.stringify({ command: "octavius_caption_file_plan", args: { request } }) + "\n",
    encoding: "utf8", windowsHide: true,
  });
  if (result.error || result.status !== 0) throw result.error ?? new Error(result.stderr);
  const response = JSON.parse(result.stdout.trim());
  if (response.error) throw new Error(response.error.message);
  return response.ok.plan as NativeCaptionFilePlan["plan"];
}
