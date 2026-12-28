import assert from "node:assert/strict";
import { test } from "node:test";
import { listAudioOutputDevices, selectAudioOutputDevice } from "../src/features/editor/bridge/native-audio-output";
import { createNativeContentRouter } from "../src/features/editor/bridge/native-content-driver";
import { createNativeMediaClient } from "../src/features/editor/bridge/native-media-client";
import { createNativeWaveformClient } from "../src/features/editor/bridge/native-waveform-client";
import { cancelExportPreview } from "../src/features/editor/export-workspace/export-client";
import { sendOverlay } from "../src/features/editor/scene/guides/native-passive-overlays";
import { setProjectName } from "../src/features/editor/engine/commands";

test("native surface calls retain their command names and arguments", async () => {
  const calls: Array<{ command: string; args?: Record<string, unknown> }> = [];
  const fence = { epoch: "ci-project", revision: 4 };
  const invoke = <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
    calls.push({ command, args });
    let result: unknown = [];
    if (command === "octavius_store_fence") result = fence;
    if (command === "octavius_dispatch_batch_fenced") {
      result = {
        applied: true, fence: { ...fence, revision: 5 },
        receipt: {
          transaction: "ci-batch", commandTag: "EDIT_GESTURE_BATCH", payloadDigest: 1,
          base: fence, result: { ...fence, revision: 5 }, outcome: "committed",
        },
      };
    }
    return Promise.resolve(result as T);
  };
  const previous = Object.getOwnPropertyDescriptor(globalThis, "window");
  Object.defineProperty(globalThis, "window", {
    configurable: true, value: { __TAURI_INTERNALS__: { invoke } },
  });
  try {
    await listAudioOutputDevices();
    await selectAudioOutputDevice("Speakers");
    const router = createNativeContentRouter(invoke);
    assert.deepEqual(await router.getProjectFence!(), fence);
    assert.equal(await router.batchCommands!([setProjectName("CI")], {
      transactionId: "ci-batch", expectedFence: fence,
    }), true);
    const media = createNativeMediaClient(invoke);
    await media.prepareRelinkMedia!("clip.mp4", fence.epoch);
    await media.ingestBlobStatus!("upload-1");
    const waveform = createNativeWaveformClient(invoke);
    await waveform.prepareWaveform({ nativePath: "audio.wav", durationSec: 2 });
    cancelExportPreview(42);
    await sendOverlay(null);

    assert.deepEqual(calls.map((c) => c.command), [
      "octavius_audio_output_devices", "octavius_audio_output_set",
      "octavius_store_fence", "octavius_dispatch_batch_fenced",
      "octavius_prepare_relink_media", "octavius_ingest_blob_status",
      "octavius_audio_waveform_prepare", "octavius_cancel_export_preview",
      "octavius_preview_surface_set_overlay",
    ]);
    assert.deepEqual(calls[1].args, { name: "Speakers" });
    assert.deepEqual(calls[3].args?.expectedFence, fence);
    assert.deepEqual(calls[4].args, { path: "clip.mp4", expectedEpoch: fence.epoch });
    assert.deepEqual(calls[5].args, { uploadId: "upload-1" });
    assert.deepEqual(calls[6].args, {
      nativePath: "audio.wav", durationSec: 2, assetId: null, audioStream: null,
    });
    assert.deepEqual(calls[7].args, { reqId: 42 });
    assert.deepEqual(calls[8].args, { overlay: null });
  } finally {
    if (previous) Object.defineProperty(globalThis, "window", previous);
    else Reflect.deleteProperty(globalThis, "window");
  }
});
