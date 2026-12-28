import assert from "node:assert/strict";
import test from "node:test";
import { AudioParamSyncController } from "../src/features/editor/bridge/audio-param-sync";
import { setAudioSessionToken } from "../src/features/editor/bridge/audio-session-owner";
import { runProjectSwitch } from "../src/features/editor/bridge/project-switch";

const turn = () => new Promise<void>(resolve => setImmediate(resolve));

test("audio callbacks ignore superseded failures and replaced sessions", async () => {
  const originalWindow = Object.getOwnPropertyDescriptor(globalThis, "window");
  Object.defineProperty(globalThis, "window", { configurable: true, value: {
    __TAURI_INTERNALS__: { invoke() {}, transformCallback() {}, unregisterCallback() {} },
  } });
  try {
    setAudioSessionToken("old");
    let rejectFirst!: (error: Error) => void;
    let calls = 0, current = 0, failures = 0;
    const gate = new Promise<null>((_, reject) => { rejectFirst = reject; });
    const sync = new AudioParamSyncController({
      transport: { sessionSetEffectParam: () => ++calls === 1 ? gate : Promise.resolve(null) } as never,
      scheduleFrame: cb => { queueMicrotask(cb); return 1; }, cancelFrame: () => {},
      onSessionCurrent: () => { current++; }, onFailure: () => { failures++; },
    });
    const update = { type: "effect-param" as const, clipId: "c", effectId: "e", param: "gain", value: 1 };
    sync.queue(update);
    await turn();
    sync.queue({ ...update, value: 2 });
    await turn();
    rejectFirst(new Error("obsolete"));
    await sync.flush();
    assert.deepEqual({ calls, current, failures, stale: sync.getStaleResponsesRejected() },
      { calls: 2, current: 1, failures: 0, stale: 1 });

    let resolve!: (value: null) => void;
    const delayed = new Promise<null>(r => { resolve = r; });
    const old = new AudioParamSyncController({
      transport: { sessionSetEffectParam: () => delayed } as never,
      scheduleFrame: cb => { queueMicrotask(cb); return 1; }, cancelFrame: () => {},
      onSessionCurrent: () => { current++; }, onFailure: () => { failures++; },
    });
    old.queue(update);
    await turn();
    setAudioSessionToken("new");
    resolve(null);
    await old.flush();
    assert.equal(old.getStaleResponsesRejected(), 1);
    assert.equal(current, 1);

    old.queue(update);
    await runProjectSwitch(async () => { await turn(); });
    await old.flush();
    assert.equal(current, 1);
  } finally {
    setAudioSessionToken(null);
    if (originalWindow) Object.defineProperty(globalThis, "window", originalWindow);
    else Reflect.deleteProperty(globalThis, "window");
  }
});
