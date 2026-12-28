/**
 * tests/export-workspace-contract.test.ts
 *
 * Contract tests for the frontend export workspace:
 *   - canonical camelCase config shape, clamping and codec legality;
 *   - capability-filtered presets (no unsupported codec is ever selected);
 *   - derived size estimate and honest CQ approximation;
 *   - IPC argument names and commands via an injected invoke stub;
 *   - source-text wire literals (bridge-wiring gate).
 *
 * RUN: node --import tsx --test apps/editor-ui/tests/export-workspace-contract.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import {
  coerceConfig,
  defaultConfig,
  legalAudioCodecs,
  legalCodecs,
  qualityScale,
} from "../src/features/editor/render/export/export-config";
import {
  coerceCapabilities,
  containersFor,
  emptyCapabilities,
  hdrSupported,
  hasCapabilities,
  type ExportCapabilities,
} from "../src/features/editor/render/export/export-capabilities";
import { applyPreset, presetById } from "../src/features/editor/render/export/export-presets";
import { estimateSize } from "../src/features/editor/export-workspace/estimate";
import {
  cancelExport,
  fetchCapabilities,
  fetchExportStatus,
  rationalFromFrameRate,
  renderPreviewFrame,
  type NativeInvoke,
  startArgsFromConfig,
  startExport,
} from "../src/features/editor/export-workspace/export-client";
import {
  dequeueJob,
  enqueueJob,
  type QueuedJob,
} from "../src/features/editor/export-workspace/job-tracking";

const HERE = dirname(fileURLToPath(import.meta.url));
const SRC = join(HERE, "../src/features/editor");
const CLIENT_SRC = join(HERE, "../src/features/editor/export-workspace/export-client.ts");
const PAGE_SRC = join(HERE, "../src/app/export/page.tsx");

function capsWith(overrides: Partial<ExportCapabilities>): ExportCapabilities {
  return {
    ...emptyCapabilities(),
    ffmpegVersion: "ffmpeg 7.0",
    containers: ["mp4", "mov", "mxf"],
    videoEncoders: { libx264: "h264", prores_ks: "prores", dnxhd: "dnxhd" },
    audioEncoders: { aac: "aac", pcm_s16le: "pcm" },
    qualityScales: { h264: { min: 0, max: 51, default: 23, label: "CRF" } },
    presets: ["medium", "fast"],
    ...overrides,
  };
}

// ── canonical config ────────────────────────────────────────────────────────

test("defaultConfig has the canonical v1 camelCase shape", () => {
  const config = defaultConfig({ width: 1080, height: 1920, fps: 24 });
  assert.equal(config.version, 1);
  assert.equal(config.renderingProfile, "rgba8_fast");
  assert.equal(config.container, "mp4");
  assert.equal(config.video.width, 1080);
  assert.equal(config.video.height, 1920);
  assert.equal(config.video.frameRate, 24);
  assert.equal(config.video.rateControl, "vbr");
  assert.equal(config.video.accel, "auto");
  assert.equal(config.audio.sampleRate, 48000);
  assert.equal(config.audio.channels, "stereo");
  assert.equal(config.processing.hdr, false);
  assert.equal(config.output.directory, "");
});

test("renderingProfile survives canonical coercion and rejects unknown spellings", () => {
  const quality = coerceConfig({
    ...defaultConfig(),
    renderingProfile: "rgba16_float_quality",
  });
  assert.equal(quality.renderingProfile, "rgba16_float_quality");

  const bogus = coerceConfig({
    ...defaultConfig(),
    renderingProfile: "not-a-profile",
  });
  assert.equal(bogus.renderingProfile, "rgba8_fast", "unknown profiles never silently become FP16");
});

test("coerceConfig clamps numbers, rejects illegal pairings and drops extras", () => {
  const coerced = coerceConfig({
    version: 9,
    container: "webm",
    video: {
      codec: "h264", // illegal in WebM
      width: -5,
      height: 99999,
      frameRate: 500,
      rateControl: "cq",
      quality: 999,
      accel: "turbo",
    },
    audio: { codec: "eac3", sampleRate: 22050, channels: "5.1" },
    processing: { hdr: "yes" },
    output: { filename: "", directory: 42 },
    injectedField: true,
  });
  assert.equal(coerced.version, 1);
  assert.equal(coerced.container, "webm");
  assert.equal(coerced.video.codec, "av1");
  assert.equal(coerced.video.width, 16);
  assert.equal(coerced.video.height, 8192);
  assert.equal(coerced.video.frameRate, 240);
  assert.equal(coerced.video.rateControl, "cq");
  assert.equal(coerced.video.quality, 100);
  assert.equal(coerced.video.accel, "auto");
  assert.equal(coerced.audio.codec, "opus");
  assert.equal(coerced.audio.sampleRate, 48000);
  assert.equal(coerced.audio.channels, "stereo");
  assert.equal(coerced.processing.hdr, false);
  assert.equal(coerced.output.filename, "Octavius_Export");
  assert.equal("injectedField" in coerced, false);
});

test("legalCodecs/legalAudioCodecs filter by container and shell encoders", () => {
  const caps = capsWith({});
  assert.deepEqual(legalCodecs("mp4", null), ["h264", "h265", "av1", "vp9"]);
  assert.deepEqual(legalCodecs("mp4", caps), ["h264"]);
  // One ProRes encoder can produce every ProRes variant; DNx shares one too.
  assert.ok(legalCodecs("mov", caps).includes("prores422_hq"));
  assert.ok(legalCodecs("mov", caps).includes("dnxhd"));
  assert.ok(!legalCodecs("mov", caps).includes("uncompressed"));
  assert.deepEqual(legalAudioCodecs("mxf", caps), ["pcm", "none"]);
  assert.deepEqual(legalAudioCodecs("mp4", caps), ["aac", "pcm", "none"]);
  assert.ok(legalCodecs("webm", caps).length === 0);
});

test("qualityScale uses the codec's real range from capabilities", () => {
  const scale = qualityScale(capsWith({}), "h264");
  assert.deepEqual(scale, { min: 0, max: 51, default: 23 });
  assert.deepEqual(qualityScale(null, "h264"), { min: 0, max: 100, default: 75 });
});

// ── capabilities ────────────────────────────────────────────────────────────

test("coerceCapabilities rejects junk and treats absent features as unsupported", () => {
  const caps = coerceCapabilities({
    ffmpegVersion: 12,
    containers: ["mp4", 7, "webm"],
    videoEncoders: { libx264: "h264", empty: "" },
    hw: { detected: "nvenc", verified: ["nvenc"] },
    qualityScales: { h264: { min: 51, max: 0, default: 999, label: 3 } },
  });
  assert.equal(caps.ffmpegVersion, "");
  assert.deepEqual(caps.containers, ["mp4", "webm"]);
  assert.deepEqual(caps.videoEncoders, { libx264: "h264" });
  assert.deepEqual(caps.hw.verified, ["nvenc"]);
  assert.equal(caps.qualityScales.h264.min, 0);
  assert.equal(caps.qualityScales.h264.max, 51);
  assert.equal(caps.qualityScales.h264.default, 51);
  assert.equal(hdrSupported(caps, "h264"), false);
  assert.deepEqual(containersFor(caps), ["mp4", "webm"]);
});

test("hasCapabilities separates empty shell from a real report", () => {
  assert.equal(hasCapabilities(null), false);
  assert.equal(hasCapabilities(emptyCapabilities()), false);
  assert.equal(hasCapabilities(capsWith({})), true);
  assert.equal(hdrSupported(capsWith({ hdrCodecs: ["h265"] }), "h265"), true);
});

// ── presets ─────────────────────────────────────────────────────────────────

test("video presets set real platform geometry and codecs", () => {
  const base = defaultConfig({ width: 3840, height: 2160, fps: 60 });
  const youtube = applyPreset("youtube", base, null);
  assert.equal(youtube.container, "mp4");
  assert.equal(youtube.video.codec, "h264");
  assert.equal(youtube.audio.codec, "aac");
  assert.equal(youtube.video.width, 1920);
  assert.equal(youtube.video.height, 1080);

  const reels = applyPreset("instagram", base, null);
  assert.equal(reels.video.width, 1080);
  assert.equal(reels.video.height, 1920);
  const tiktok = applyPreset("tiktok", base, null);
  assert.equal(tiktok.video.height, 1920);
});

test("archive and broadcast presets are refused unless capabilities support them", () => {
  const base = defaultConfig();
  const limited = capsWith({ videoEncoders: { libx264: "h264" } });
  const archive = presetById("archive")!;
  const broadcast = presetById("broadcast")!;
  assert.equal(archive.availability(limited).available, false);
  assert.equal(broadcast.availability(limited).available, false);
  assert.equal(applyPreset("archive", base, limited).container, "mp4");

  const full = capsWith({
    videoEncoders: { libx264: "h264", prores_ks: "prores", dnxhd: "dnxhd" },
  });
  assert.equal(archive.availability(full).available, true);
  assert.equal(broadcast.availability(full).available, true);
  const applied = applyPreset("archive", base, full);
  assert.equal(applied.container, "mov");
  assert.equal(applied.video.codec, "prores422_hq");
  assert.ok(legalCodecs(applied.container, full).includes(applied.video.codec as never));
});

// ── estimate ────────────────────────────────────────────────────────────────

test("size estimate derives from bitrate, duration and audio overhead", () => {
  const config = defaultConfig();
  const cbr = { ...config, video: { ...config.video, rateControl: "cbr" as const, targetBitrateKbps: 16000 } };
  const tenSeconds = estimateSize(cbr, 10_000);
  assert.equal(tenSeconds.approximate, false);
  assert.ok(Math.abs(tenSeconds.bytes - (16000 * 1000 * 10) / 8 * 1.02 - 192 * 1000 * 10 / 8 * 1.02) < 1);
  assert.equal(estimateSize(config, 0).label, "—");

  const cq = { ...config, video: { ...config.video, rateControl: "cq" as const } };
  assert.equal(estimateSize(cq, 10_000).approximate, true);
  assert.match(estimateSize(cq, 10_000).label, /^~/);
});

// ── IPC wire ────────────────────────────────────────────────────────────────

test("start arguments keep the existing wire names and carry authoritative config", async () => {
  const config = coerceConfig(defaultConfig());
  const args = startArgsFromConfig(config, { width: 1920, height: 1080, fps: 24, durationMs: 9000 }, null);
  for (const key of [
    "outputPath",
    "assetDir",
    "fps",
    "width",
    "height",
    "container",
    "codec",
    "audioCodec",
    "quality",
    "rangeInMs",
    "rangeOutMs",
    "config",
  ]) {
    assert.ok(key in args, `missing wire key ${key}`);
  }
  assert.equal(args.rangeOutMs, 9000);
  assert.equal(args.config, config);

  const calls: Array<{ command: string; payload?: Record<string, unknown> }> = [];
  const invoke = (<T>(command: string, payload?: Record<string, unknown>): Promise<T> | null => {
    calls.push({ command, payload });
    return Promise.resolve("job-1" as T);
  });
  assert.equal(await startExport(args, invoke), "job-1");
  assert.equal(calls[0].command, "octavius_export_start");
  assert.equal((calls[0].payload as Record<string, unknown>).config, config);
});

test("capabilities/status/cancel/frame clients issue the declared commands", async () => {
  const calls: string[] = [];
  const invoke = (<T>(command: string): Promise<T> | null => {
    calls.push(command);
    if (command === "octavius_export_capabilities") {
      return Promise.resolve({ ffmpegVersion: "7.0", containers: ["mp4"] } as T);
    }
    if (command === "octavius_export_status") {
      return Promise.resolve([{ id: "j", name: "n", status: "Running", progress_0_1: 0.5 }] as T);
    }
    if (command === "octavius_render_frame") {
      return Promise.resolve({ png_base64: "AAAA", width: 100, height: 200 } as T);
    }
    return Promise.resolve(true as T);
  });
  assert.equal((await fetchCapabilities(invoke))?.ffmpegVersion, "7.0");
  assert.equal((await fetchExportStatus(invoke))[0].progress_0_1, 0.5);
  assert.equal(await cancelExport("j", invoke), true);
  const frame = await renderPreviewFrame(1234, 100, 200, invoke);
  assert.equal(frame?.pngBase64, "AAAA");
  assert.deepEqual(calls, [
    "octavius_export_capabilities",
    "octavius_export_status",
    "octavius_export_cancel",
    "octavius_render_frame",
  ]);
});

test("export preview rejects an empty native still", async () => {
  const invoke: NativeInvoke = <T>() => Promise.resolve({ png_base64: "" } as T);
  await assert.rejects(renderPreviewFrame(0, 100, 100, invoke), /no image data/);
});

test("wire literals stay visible for the bridge gate", () => {
  const client = readFileSync(CLIENT_SRC, "utf8");
  const page = readFileSync(PAGE_SRC, "utf8");
  for (const literal of [
    "octavius_export_capabilities",
    "octavius_export_start",
    "octavius_export_status",
    "octavius_export_cancel",
    "octavius_render_frame",
  ]) {
    assert.ok(client.includes(`"${literal}"`), `${literal} must be a literal invoke target`);
  }
  assert.match(page, /useExportWorkspace/);
  assert.match(page, /PresetsPanel/);
  assert.match(page, /PreviewPanel/);
  assert.match(page, /SettingsPanel/);
  assert.match(page, /BottomBar/);
});

// ── Phase 3 / Issue #11: deferred queue + buffer gating ─────────────────────

test("local queue helpers append and remove without mutating the source list", () => {
  const config = coerceConfig(defaultConfig());
  const first: QueuedJob = { id: "local-1", name: "MP4 · H264 1920×1080", config, queuedAt: 1 };
  const second: QueuedJob = { id: "local-2", name: "MP4 · H264 1920×1080", config, queuedAt: 2 };
  const empty: QueuedJob[] = [];
  const one = enqueueJob(empty, first);
  const two = enqueueJob(one, second);
  assert.deepEqual(empty, []);
  assert.deepEqual(one, [first]);
  assert.deepEqual(two, [first, second]);
  assert.deepEqual(dequeueJob(two, "local-1"), [second]);
  assert.deepEqual(dequeueJob(two, "missing"), [first, second]);
  assert.deepEqual(two, [first, second]);
});

test("coerceConfig drops bufferSizeKb for native-h264 but keeps it for ffmpeg", () => {
  const base = defaultConfig();
  const raw = (backend: string) => ({
    ...base,
    video: { ...base.video, backend, rateControl: "vbr", bufferSizeKb: 12345 },
  });
  const native = coerceConfig(raw("native-h264"));
  assert.equal(native.video.backend, "native-h264");
  assert.equal("bufferSizeKb" in native.video, false);
  assert.equal(native.video.bufferSizeKb, undefined);

  const ffmpeg = coerceConfig(raw("ffmpeg"));
  assert.equal(ffmpeg.video.backend, "ffmpeg");
  assert.equal(ffmpeg.video.bufferSizeKb, 12345);
});

test("Queue defers rendering; Start is the only path from a queued entry to launch", () => {
  const workspace = readFileSync(
    join(HERE, "../src/features/editor/export-workspace/use-export-workspace.ts"),
    "utf8",
  );
  const queueBranch = workspace.slice(
    workspace.indexOf('if (kind === "queue")'),
    workspace.indexOf("await launchExport(chosen, false)"),
  );
  assert.ok(queueBranch.length > 0, "queue branch must exist before the immediate export launch");
  assert.match(queueBranch, /enqueueJob\(previous, entry\)/);
  assert.match(queueBranch, /setQueueOpen\(true\)/);
  assert.doesNotMatch(queueBranch, /launchExport|startExport/);

  const startQueued = workspace.slice(
    workspace.indexOf("const startQueued"),
    workspace.indexOf("const removeQueued"),
  );
  assert.ok(startQueued.length > 0);
  assert.ok(
    startQueued.indexOf("dequeueJob(previous, id)") < startQueued.indexOf("launchExport("),
    "a queued entry must be dequeued before it is launched",
  );
  assert.match(startQueued, /coerceConfig\(entry\.config, capabilities\)/);
});

test("queue panel, bottom bar and video panel expose the deferred/unsupported states", () => {
  const panel = readFileSync(
    join(HERE, "../src/features/editor/export-workspace/queue-panel.tsx"),
    "utf8",
  );
  assert.match(panel, /controller\.startQueued\(queued\.id\)/);
  assert.match(panel, /controller\.removeQueued\(queued\.id\)/);
  assert.match(panel, /Waiting — press Start to render/);
  assert.match(panel, /controller\.queuedJobs\.length/);

  const bar = readFileSync(
    join(HERE, "../src/features/editor/export-workspace/bottom-bar.tsx"),
    "utf8",
  );
  assert.match(bar, /does not start rendering/);
  assert.match(bar, /controller\.queuedJobs\.length/);
  assert.doesNotMatch(bar, /Start export and open the queue/);

  const video = readFileSync(
    join(HERE, "../src/features/editor/export-workspace/video-panel.tsx"),
    "utf8",
  );
  assert.match(video, /v\.backend === "native-h264"/);
  assert.match(video, /UnsupportedRow label="Buffer Size"/);
  assert.match(video, /Not supported by the native H\.264 encoder\./);
});

// ── Phase 4 P1 (D7): one rational-rate derivation for export ────────────────

test("rationalFromFrameRate invalid input falls back to the unified 30/1", () => {
  assert.deepEqual(rationalFromFrameRate(0), { num: 30, den: 1 });
  assert.deepEqual(rationalFromFrameRate(-5), { num: 30, den: 1 });
  assert.deepEqual(rationalFromFrameRate(Number.NaN), { num: 30, den: 1 });
  assert.deepEqual(rationalFromFrameRate(Number.POSITIVE_INFINITY), { num: 30, den: 1 });
});

test("startArgsFromConfig preserves the exact source pair when config matches it", () => {
  const config = coerceConfig(defaultConfig());
  // Config float is the derived shadow of 48000/1001; millihertz rounding of
  // the float (47952/1000 -> 5994/125) must NOT replace the exact pair.
  const withShadow = {
    ...config,
    video: { ...config.video, frameRate: 48000 / 1001 },
  };
  const args = startArgsFromConfig(
    withShadow,
    { width: 1920, height: 1080, fps: 48000 / 1001, fpsNum: 48000, fpsDen: 1001, durationMs: 5000 },
    null,
  );
  assert.equal(args.fpsNum, 48000);
  assert.equal(args.fpsDen, 1001);
  assert.equal(args.fps, 48);
});

test("startArgsFromConfig honours an explicitly changed config rate over the source pair", () => {
  const config = coerceConfig(defaultConfig());
  const changed = { ...config, video: { ...config.video, frameRate: 25 } };
  const args = startArgsFromConfig(
    changed,
    { width: 1920, height: 1080, fps: 30, fpsNum: 30, fpsDen: 1, durationMs: 5000 },
    null,
  );
  assert.equal(args.fpsNum, 25);
  assert.equal(args.fpsDen, 1);
});

test("WS adapter submits the exact fps pair instead of a rounded integer only", () => {
  const adapter = readFileSync(
    join(HERE, "../src/features/editor/render/native-export-adapter/part_02.ts"),
    "utf8",
  );
  assert.match(adapter, /fps_num: snapshot\.fpsNum \?\? 0/);
  assert.match(adapter, /fps_den: snapshot\.fpsDen \?\? 0/);
});
