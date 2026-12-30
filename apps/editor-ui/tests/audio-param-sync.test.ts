import test, { beforeEach, afterEach } from "node:test";
import { setAudioSessionToken } from "../src/features/editor/bridge/audio-session-owner";
beforeEach(() => setAudioSessionToken("test-session"));
afterEach(() => setAudioSessionToken(null));
import assert from "node:assert/strict";
import {
  AudioParamSyncController,
  type AudioSyncUpdate,
} from "../src/features/editor/bridge/audio-param-sync";
import type { NativeAudioTransport } from "../src/features/editor/bridge/native-audio-transport";

test("AudioParamSyncController coalesces rapid parameter changes into single dispatch", async () => {
  const calls: Array<{ clipId: string; effectId: string; param: string; value: number }> = [];
  let frameCallback: (() => void) | null = null;
  let markedCurrentCount = 0;

  const mockTransport = {
    sessionSetEffectParam: async (clipId: string, effectId: string, param: string, value: number) => {
      calls.push({ clipId, effectId, param, value });
      return null;
    },
  } as unknown as NativeAudioTransport;

  const controller = new AudioParamSyncController({
    transport: mockTransport,
    scheduleFrame: (cb) => {
      frameCallback = cb;
      return 1;
    },
    cancelFrame: () => {
      frameCallback = null;
    },
    onSessionCurrent: () => {
      markedCurrentCount++;
    },
  });

  // Rapidly queue 5 parameter changes (as during a fast slider drag)
  controller.queue({ type: "effect-param", clipId: "c1", effectId: "fx1", param: "gainDb", value: 1.0 });
  controller.queue({ type: "effect-param", clipId: "c1", effectId: "fx1", param: "gainDb", value: 2.5 });
  controller.queue({ type: "effect-param", clipId: "c1", effectId: "fx1", param: "gainDb", value: 3.0 });
  controller.queue({ type: "effect-param", clipId: "c1", effectId: "fx1", param: "gainDb", value: 4.2 });
  controller.queue({ type: "effect-param", clipId: "c1", effectId: "fx1", param: "gainDb", value: 6.0 });

  assert.equal(controller.getPendingCount(), 1, "Only 1 coalesced pending item exists");
  assert.equal(calls.length, 0, "No dispatch occurred before the frame fired");

  // Fire frame
  assert.ok(frameCallback, "Frame callback was registered");
  (frameCallback as () => void)();

  // Wait for microtasks
  await new Promise((r) => setTimeout(r, 10));

  assert.equal(calls.length, 1, "Only 1 call reached the native transport");
  assert.equal(calls[0].value, 6.0, "The latest parameter value was delivered");
  assert.equal(markedCurrentCount, 1, "Session was marked current on completion");
});

test("AudioParamSyncController routes clip volume and keyframes correctly", async () => {
  const volumeCalls: Array<{ clipId: string; volumePct: number }> = [];
  const keyframeCalls: Array<{ clipId: string; tracks: Record<string, unknown> }> = [];
  let frameCb: (() => void) | null = null;
  let sessionMarkedCurrent = false;

  const mockTransport = {
    sessionSetClipVolume: async (clipId: string, volumePct: number) => {
      volumeCalls.push({ clipId, volumePct });
      return null;
    },
    sessionSetClipKeyframes: async (clipId: string, tracks: Record<string, unknown>) => {
      keyframeCalls.push({ clipId, tracks });
      return null;
    },
  } as unknown as NativeAudioTransport;

  const controller = new AudioParamSyncController({
    transport: mockTransport,
    scheduleFrame: (cb) => {
      frameCb = cb;
      return 1;
    },
    cancelFrame: () => {
      frameCb = null;
    },
    onSessionCurrent: () => {
      sessionMarkedCurrent = true;
    },
  });

  controller.queue({ type: "clip-volume", clipId: "clip_audio_1", volumePct: 85 });
  controller.queue({
    type: "clip-keyframes",
    clipId: "clip_audio_1",
    tracks: { volume: { property: "volume", keyframes: [{ id: "k1", time: 0, value: 85 }] } },
  });

  assert.ok(frameCb);
  (frameCb as () => void)();
  await new Promise((r) => setTimeout(r, 10));

  assert.equal(volumeCalls.length, 1);
  assert.equal(volumeCalls[0].volumePct, 85);
  assert.equal(keyframeCalls.length, 1);
  assert.ok("volume" in keyframeCalls[0].tracks);
  assert.equal(sessionMarkedCurrent, true);
});

test("AudioParamSyncController flush() immediately executes pending updates and awaits in-flight", async () => {
  const calls: number[] = [];
  const mockTransport = {
    sessionSetEffectParam: async (_c: string, _fx: string, _p: string, value: number) => {
      await new Promise((r) => setTimeout(r, 20));
      calls.push(value);
      return null;
    },
  } as unknown as NativeAudioTransport;

  const controller = new AudioParamSyncController({
    transport: mockTransport,
  });

  controller.queue({ type: "effect-param", clipId: "c1", effectId: "fx1", param: "gainDb", value: 12.0 });
  assert.equal(controller.getPendingCount(), 1);

  await controller.flush();
  assert.equal(controller.getPendingCount(), 0);
  assert.equal(calls.length, 1);
  assert.equal(calls[0], 12.0);
});

test("AudioParamSyncController handles transport rejections gracefully without throwing", async () => {
  let markCurrentCalled = false;
  const mockTransport = {
    sessionSetEffectParam: async () => {
      throw new Error("unsupported:no-active-session");
    },
  } as unknown as NativeAudioTransport;

  const controller = new AudioParamSyncController({
    transport: mockTransport,
    onSessionCurrent: () => {
      markCurrentCalled = true;
    },
  });

  controller.queue({ type: "effect-param", clipId: "c1", effectId: "fx1", param: "gainDb", value: 5.0 });
  await assert.doesNotReject(async () => {
    await controller.flush();
  });
  assert.equal(markCurrentCalled, false, "Did not mark current when transport rejected");
});

test("queued audio updates retain their original session token", async () => {
  const tokens: string[] = [];
  const transport = {
    sessionSetClipVolume: async (_id: string, _volume: number, token: string) => {
      tokens.push(token);
      return null;
    },
  } as unknown as NativeAudioTransport;
  const controller = new AudioParamSyncController({
    transport, scheduleFrame: () => 1, cancelFrame: () => {}, onSessionCurrent: () => {},
  });
  controller.queue({ type: "clip-volume", clipId: "c", volumePct: 50 });
  setAudioSessionToken("replacement-session");
  await controller.flush();
  assert.deepEqual(tokens, ["test-session"]);
});
