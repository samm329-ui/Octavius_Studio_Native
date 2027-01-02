/**
 * Tests for the agent-harness upgrade: audio DSP tools, masks, blend modes,
 * speed ramps, agent task transactions, text animations, curves, and the
 * slash-command fixes.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { engineStore, type Clip, type Track } from "../src/features/editor/engine/engine-core";
import { nativeAiTest, seedNativeAiProject, settleNativeAiProjection } from "./ai-native-fixture";
import { buildEditorTools } from "../src/features/editor/ai/tools/registry";
import { parseSlashCommand } from "../src/features/editor/ai/slash-commands";
import { CAPABILITIES } from "../src/features/editor/ai/capability-map";
import {
  hasVisionCapability,
  visionUnavailableMessage,
  estimateCostUsd,
} from "../src/features/editor/ai/runtime/model-capabilities";

async function setEngineState(partial: Record<string, unknown>) {
  await seedNativeAiProject(partial as never);
}

function clip(id: string, name: string, trackId: string, from: number, to: number, extra: Partial<Clip> = {}): Clip {
  return {
    id,
    name,
    type: "video",
    trackId,
    display: { from, to },
    trim: { from: 0, to: to - from },
    transform: { x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5 },
    details: {},
    appliedEffects: [],
    effectIds: [],
    keyframeIds: [],
    ...extra,
  } as Clip;
}

function track(id: string, type: string, name: string, order: number): Track {
  return { id, type, group: type === "audio" ? "audio" : type === "caption" ? "subtitle" : type === "text" ? "text" : type === "video" ? "video" : "overlay", name, order, clipIds: [], volume: 1 } as unknown as Track;
}

const tools = Object.fromEntries(Object.entries(buildEditorTools()).map(([name, raw]) => {
  const tool = raw as any;
  return [name, { ...tool, execute: async (...args: unknown[]) => {
    const result = await tool.execute(...args);
    await settleNativeAiProjection();
    return result;
  } }];
})) as Record<string, any>;

// ── Audio DSP ─────────────────────────────────────────────────────────────────

test("audio catalog exposes the production DSP library", async () => {
  const r = await tools.get_audio_effect_catalog.execute({}, {});
  assert.equal(r.ok, true);
  const kinds = r.effects.map((e: any) => e.kind);
  for (const expected of ["compressor", "parametric-eq", "loudness-normalize", "noise-reduction", "reverb", "pitch-shift", "limiter"]) {
    assert.ok(kinds.includes(expected), `expected ${expected} in catalog`);
  }
  // All controls documented with real ranges.
  const comp = r.effects.find((e: any) => e.kind === "compressor");
  assert.ok(comp.controls.length > 0);
});

nativeAiTest("apply_audio_effect rejects video-only clips types and unknown kinds", async () => {
  await setEngineState({ clips: { c1: clip("c1", "A", "tV1", 0, 5000) }, tracks: { tV1: track("tV1", "video", "V1", 0) } });
  const bad = await tools.apply_audio_effect.execute({ clipId: "c1", kind: "not-real" }, {});
  assert.equal(bad.ok, false);
});

nativeAiTest("apply_audio_effect applies compressor to an audio clip with defaults", async () => {
  await setEngineState({
    tracks: { tA1: track("tA1", "audio", "A1", 0) },
    clips: { a1: { ...clip("a1", "Voice", "tA1", 0, 5000), type: "audio" } },
  });
  const r = await tools.apply_audio_effect.execute({ clipId: "a1", kind: "compressor" }, {});
  assert.equal(r.ok, true);
  assert.equal(r.verified, true);
  assert.ok(r.finalParams && Object.keys(r.finalParams).length > 0, "defaults merged");
  const applied = engineStore.getState().clips.a1.appliedEffects.find((e: any) => e.kind === "compressor");
  assert.ok(applied, "compressor applied");
  // update + remove round-trip
  const u = await tools.update_audio_effect.execute({ clipId: "a1", kind: "compressor", params: { ratio: 6 } }, {});
  assert.equal(u.ok, true);
  const rm = await tools.remove_audio_effect.execute({ clipId: "a1", kind: "compressor" }, {});
  assert.equal(rm.ok, true);
});

nativeAiTest("apply_effect (dual registry) accepts an audio kind directly", async () => {
  await setEngineState({
    tracks: { tA1: track("tA1", "audio", "A1", 0) },
    clips: { a1: { ...clip("a1", "Voice", "tA1", 0, 5000), type: "audio" } },
  });
  const r = await tools.apply_effect.execute({ clipId: "a1", kind: "reverb" }, {});
  assert.equal(r.ok, true);
  assert.equal(r.domain, "audio");
});

nativeAiTest("set_audio_fades writes fadeInMs/fadeOutMs and validates duration", async () => {
  await setEngineState({ clips: { c1: clip("c1", "A", "tV1", 0, 5000) }, tracks: { tV1: track("tV1", "video", "V1", 0) } });
  const r = await tools.set_audio_fades.execute({ clipId: "c1", fadeInMs: 300, fadeOutMs: 800 }, {});
  assert.equal(r.ok, true);
  const d = engineStore.getState().clips.c1.details as any;
  assert.equal(d.fadeInMs, 300);
  assert.equal(d.fadeOutMs, 800);
  const tooLong = await tools.set_audio_fades.execute({ clipId: "c1", fadeInMs: 99999 }, {});
  assert.equal(tooLong.ok, false);
});

// ── Ducking ───────────────────────────────────────────────────────────────────

nativeAiTest("duck_audio_under_clips keys music volume under speech", async () => {
  await setEngineState({
    tracks: { tMusic: track("tMusic", "audio", "Music", 0), tVox: track("tVox", "audio", "Dialogue", 1) },
    clips: {
      m1: { ...clip("m1", "Song", "tMusic", 0, 10000), type: "audio" },
      v1: { ...clip("v1", "Talk", "tVox", 2000, 5000), type: "audio" },
    },
  });
  const r = await tools.duck_audio_under_clips.execute({ duckedVolumePercent: 20 }, {});
  assert.equal(r.ok, true, r.error ?? "");
  assert.equal(r.duckedClips, 1);
  const kfs = engineStore.getState().keyframesByClip.m1.volume;
  assert.ok(kfs.keyframes.length >= 4, `expected >= 4 keyframes, got ${kfs.keyframes.length}`);
  const dipped = kfs.keyframes.some((k: any) => k.value === 20);
  assert.ok(dipped, "volume dips to 20%");
});

nativeAiTest("reset_audio_ducking removes volume keyframes", async () => {
  await setEngineState({
    tracks: { tMusic: track("tMusic", "audio", "Music", 0), tVox: track("tVox", "audio", "Dialogue", 1) },
    clips: {
      m1: { ...clip("m1", "Song", "tMusic", 0, 10000), type: "audio" },
      v1: { ...clip("v1", "Talk", "tVox", 2000, 5000), type: "audio" },
    },
  });
  await tools.duck_audio_under_clips.execute({}, {});
  const r = await tools.reset_audio_ducking.execute({}, {});
  assert.equal(r.ok, true);
  assert.equal(engineStore.getState().keyframesByClip.m1?.volume, undefined);
});

// ── Masks ─────────────────────────────────────────────────────────────────────

nativeAiTest("mask add/update/remove round-trip with percent geometry", async () => {
  await setEngineState({ clips: { c1: clip("c1", "A", "tV1", 0, 5000) }, tracks: { tV1: track("tV1", "video", "V1", 0) } });
  const add = await tools.add_mask.execute({ clipId: "c1", shape: "ellipse", centerX: 50, centerY: 50, radiusX: 20, radiusY: 30, feather: 10 }, {});
  assert.equal(add.ok, true, add.error ?? "");
  const masks = (engineStore.getState().clips.c1.details as any).masks;
  assert.equal(masks.masks.length, 1);
  assert.equal(masks.masks[0].shape, "ellipse");
  assert.equal(masks.masks[0].feather, 10);

  const upd = await tools.update_mask.execute({ clipId: "c1", feather: 25, inverted: true }, {});
  assert.equal(upd.ok, true);
  const after = (engineStore.getState().clips.c1.details as any).masks.masks[0];
  assert.equal(after.feather, 25);
  assert.equal(after.inverted, true);

  const rm = await tools.remove_mask.execute({ clipId: "c1" }, {});
  assert.equal(rm.ok, true);
  assert.equal(((engineStore.getState().clips.c1.details as any).masks.masks).length, 0);
});

// ── Blend modes / global grading / toggle ─────────────────────────────────────

nativeAiTest("set_blend_mode persists details.blendMode", async () => {
  await setEngineState({ clips: { c1: clip("c1", "A", "tV1", 0, 5000) }, tracks: { tV1: track("tV1", "video", "V1", 0) } });
  const r = await tools.set_blend_mode.execute({ clipId: "c1", mode: "screen" }, {});
  assert.equal(r.ok, true);
  assert.equal((engineStore.getState().clips.c1.details as any).blendMode, "screen");
  const g = await tools.get_blend_mode.execute({ clipId: "c1" }, {});
  assert.equal(g.blendMode, "screen");
});

nativeAiTest("set_global_grading writes project-wide state and toggle_effect works generically", async () => {
  await setEngineState({
    clips: {
      c1: {
        ...clip("c1", "A", "tV1", 0, 5000),
        appliedEffects: [{ id: "fx1", kind: "blur", params: {}, enabled: true } as any],
      },
    },
    tracks: { tV1: track("tV1", "video", "V1", 0) },
  });
  const g = await tools.set_global_grading.execute({ enabled: true, params: { basicCorrection: { exposure: 0.2 } } }, {});
  assert.equal(g.ok, true);

  const t1 = await tools.toggle_effect.execute({ clipId: "c1", effectId: "fx1", enabled: false }, {});
  assert.equal(t1.ok, true);
  assert.equal(engineStore.getState().clips.c1.appliedEffects[0].enabled, false);
  const t2 = await tools.toggle_effect.execute({ clipId: "c1", kind: "blur", enabled: true }, {});
  assert.equal(t2.ok, true);
});

// ── Speed ramp ────────────────────────────────────────────────────────────────

nativeAiTest("set_speed_ramp creates a timeRemap hold track with normalized coverage", async () => {
  await setEngineState({ clips: { c1: clip("c1", "A", "tV1", 0, 8000) }, tracks: { tV1: track("tV1", "video", "V1", 0) } });
  const r = await tools.set_speed_ramp.execute({
    clipId: "c1",
    mode: "steps",
    segments: [{ fromMs: 2000, toMs: 6000, ratePercent: 50 }],
  }, {});
  assert.equal(r.ok, true, r.error ?? "");
  const kf = engineStore.getState().keyframesByClip.c1.timeRemap;
  const times = kf.keyframes.map((k: any) => k.time);
  assert.ok(times.includes(0), "covered at 0");
  assert.ok(times.includes(8000), "covered at end");
  const slow = kf.keyframes.find((k: any) => k.time === 2000);
  assert.equal(slow!.value, 50);
  assert.equal(slow!.interpolation, "hold");
});

nativeAiTest("set_speed_ramp smooth mode uses linear interpolation", async () => {
  await setEngineState({ clips: { c1: clip("c1", "A", "tV1", 0, 4000) }, tracks: { tV1: track("tV1", "video", "V1", 0) } });
  const r = await tools.set_speed_ramp.execute({
    clipId: "c1",
    mode: "smooth",
    segments: [{ fromMs: 0, toMs: 4000, ratePercent: 25 }],
  }, {});
  assert.equal(r.ok, true);
  const kf = engineStore.getState().keyframesByClip.c1.timeRemap;
  assert.equal(kf.keyframes[0].interpolation, "linear");
});

// ── Keyframe depth ────────────────────────────────────────────────────────────

nativeAiTest("set_keyframe accepts timeRemap and reports it via list_keyframable_properties", async () => {
  await setEngineState({ clips: { c1: clip("c1", "A", "tV1", 0, 5000) }, tracks: { tV1: track("tV1", "video", "V1", 0) } });
  const r = await tools.set_keyframe.execute({ clipId: "c1", property: "timeRemap", value: 150, timeMs: 1000 }, {});
  assert.equal(r.ok, true);
  assert.equal(r.verified, true);
  const list = await tools.list_keyframable_properties.execute({ clipId: "c1" }, {});
  const ids = list.properties.map((p: any) => p.id);
  assert.ok(ids.includes("timeRemap"), "timeRemap listed");
  assert.ok(ids.includes("opacity"));
});

nativeAiTest("set_keyframe handles effect params with kind reference + enum hold coercion", async () => {
  await setEngineState({
    clips: {
      c1: {
        ...clip("c1", "A", "tV1", 0, 5000),
        appliedEffects: [{ id: "fx1", kind: "blur", params: { amount: 0 } } as any],
      },
    },
    tracks: { tV1: track("tV1", "video", "V1", 0) },
  });
  const r = await tools.set_keyframe.execute(
    { clipId: "c1", property: "effect.blurFx.amount", value: 10, timeMs: 500 },
    {},
  );
  // kind "blurFx" doesn't exist — should fail with helpful listing
  assert.equal(r.ok, false);
  const r2 = await tools.set_keyframe.execute(
    { clipId: "c1", property: "effect.blur.amount", value: 10, timeMs: 500 },
    {},
  );
  assert.equal(r2.ok, true, r2.error ?? "");
  assert.ok(r2.property.startsWith("effect.fx1.amount"), `canonical path: ${r2.property}`);
});

// ── Curves / vignette / HSL ───────────────────────────────────────────────────

nativeAiTest("set_rgb_curve writes sorted points into lumetri curves", async () => {
  await setEngineState({ clips: { c1: clip("c1", "A", "tV1", 0, 5000) }, tracks: { tV1: track("tV1", "video", "V1", 0) } });
  const r = await tools.set_rgb_curve.execute({
    clipId: "c1",
    channel: "master",
    points: [{ x: 255, y: 255 }, { x: 0, y: 0 }, { x: 128, y: 150 }],
  }, {});
  assert.equal(r.ok, true, r.error ?? "");
  const lum = engineStore.getState().clips.c1.appliedEffects.find((e: any) => e.kind === "ocx-color-grade");
  const pts = (lum!.params as any).curves.rgbCurves.master.points;
  assert.deepEqual(pts.map((p: any) => p.x), [0, 128, 255]);
});

nativeAiTest("set_vignette + set_hsl_secondary + module reset", async () => {
  await setEngineState({ clips: { c1: clip("c1", "A", "tV1", 0, 5000) }, tracks: { tV1: track("tV1", "video", "V1", 0) } });
  const v = await tools.set_vignette.execute({ clipId: "c1", amount: 40 }, {});
  assert.equal(v.ok, true);
  const h = await tools.set_hsl_secondary.execute({
    clipId: "c1",
    hueRange: { min: 0.5, max: 0.6 },
    correction: { temperature: 20 },
  }, {});
  assert.equal(h.ok, true);
  const reset = await tools.reset_color_grading_module.execute({ clipId: "c1", module: "vignette" }, {});
  assert.equal(reset.ok, true);
  const lum = engineStore.getState().clips.c1.appliedEffects.find((e: any) => e.kind === "ocx-color-grade");
  // vignette reset to neutral amount 0; hslSecondary untouched
  assert.equal((lum!.params as any).vignette.amount, 0);
  assert.equal((lum!.params as any).hslSecondary.selector.hueRange.min, 0.5);
});

// ── Text animation ────────────────────────────────────────────────────────────

nativeAiTest("apply_text_animation writes animations + tuning, clears cleanly", async () => {
  await setEngineState({
    tracks: { tS1: track("tS1", "caption", "S1", 0) },
    clips: { cap: { ...clip("cap", "C", "tS1", 0, 3000), type: "caption", details: { text: "hello world" } } },
  });
  const r = await tools.apply_text_animation.execute({ clipId: "cap", animation: "popUp", durationMs: 300, staggerMs: 50 }, {});
  assert.equal(r.ok, true, r.error ?? "");
  const d = engineStore.getState().clips.cap.details as any;
  assert.equal(d.animations.in.name, "popUp");
  assert.equal(d.perWordStaggerMs, 50);
  const tune = await tools.set_text_animation_tuning.execute({ clipId: "cap", impactIntensity: 80, animatedWordIndices: [1] }, {});
  assert.equal(tune.ok, true);
  const d2 = engineStore.getState().clips.cap.details as any;
  assert.equal(d2.impactIntensity, 80);
  assert.deepEqual(d2.animatedWordIndices, [1]);
  const clr = await tools.clear_text_animation.execute({ clipId: "cap" }, {});
  assert.equal(clr.ok, true);
  assert.equal((engineStore.getState().clips.cap.details as any).animations.in, null);
});

nativeAiTest("apply_text_animation rejects non-text clips", async () => {
  await setEngineState({ clips: { c1: clip("c1", "A", "tV1", 0, 5000) }, tracks: { tV1: track("tV1", "video", "V1", 0) } });
  const r = await tools.apply_text_animation.execute({ clipId: "c1", animation: "popUp" }, {});
  assert.equal(r.ok, false);
});

// ── Agent task transactions ───────────────────────────────────────────────────

nativeAiTest("agent task envelope: one run of tool calls = one undoable task + task undo", async (native) => {
  const { beginAgentTask, endAgentTask, undoLastAgentTask, agentTaskHistory } =
    await import("../src/features/editor/ai/runtime/agent-tasks");
  const { withAgentTaskEnvelope } = await import("../src/features/editor/ai/runtime/agent-tasks");
  await setEngineState({ clips: { c1: clip("c1", "A", "tV1", 0, 5000) }, tracks: { tV1: track("tV1", "video", "V1", 0) } });
  const stateBefore = engineStore.getState();
  const nativeBefore = await native.project();

  const wrapped = withAgentTaskEnvelope(tools);
  beginAgentTask("test task");
  await (wrapped.set_blend_mode as any).execute({ clipId: "c1", mode: "multiply" }, {});
  await (wrapped.set_audio_fades as any).execute({ clipId: "c1", fadeInMs: 200 }, {});
  const task = endAgentTask("completed");

  assert.ok(task);
  assert.equal(task.ops.length, 2);
  // Both ops committed.
  assert.equal((engineStore.getState().clips.c1.details as any).blendMode, "multiply");
  // Task undo reverts BOTH in one step.
  const u = await undoLastAgentTask();
  assert.equal(u.ok, true);
  assert.deepEqual((await native.project()).clips, nativeBefore.clips, "native undo restores both edits");
  // The undo must restore the full meaningful project state; the restore goes
  // through LOAD_PROJECT, which normalizes `sequences.root.timebase` when unset.
  const stateAfter = engineStore.getState();
  const stripLoadTimebase = (s: typeof stateBefore) => {
    const copy = structuredClone(s);
    if (stateBefore.sequences?.root?.timebase === undefined && copy.sequences?.root) {
      delete copy.sequences.root.timebase;
    }
    return copy;
  };
  assert.deepEqual(
    stripLoadTimebase(stateAfter),
    stripLoadTimebase(stateBefore),
    "project state restored to pre-task state (excluding load-time timebase normalization)",
  );
  assert.equal(agentTaskHistory().length, 0);
});

test("agent task envelope: read-only tools do not open editor history", async () => {
  const { beginAgentTask, endAgentTask, agentTaskHistory, withAgentTaskEnvelope } = await import("../src/features/editor/ai/runtime/agent-tasks");
  const wrapped = withAgentTaskEnvelope(tools);
  beginAgentTask("read only task");
  await (wrapped.get_context as any).execute({}, {});
  endAgentTask("completed");
  assert.equal(agentTaskHistory().length, 0);
});

// ── Slash command fixes ───────────────────────────────────────────────────────

test("slash fixes: /transition /merge /organize /loop-clear + new aliases", () => {
  const t = parseSlashCommand("/transition crossfade clipA and clipB");
  assert.equal(t?.kind, "tool");
  assert.equal((t as any).name, "apply_transition");
  assert.equal((t as any).args.kind, "crossfade");
  assert.equal((t as any).args.outgoingClipId, "clipA");
  assert.equal((t as any).args.incomingClipId, "clipB");

  const m = parseSlashCommand("/merge clipA and clipB");
  assert.equal((m as any).args.clipIds?.length, 2, JSON.stringify((m as any).args));
  const m1 = parseSlashCommand("/merge solo");
  assert.equal((m1 as any).args.clipId, "solo");

  const o = parseSlashCommand("/organize interview.mp4 to Raw Footage");
  assert.equal((o as any).args.fileNames?.[0], "interview.mp4");
  assert.equal((o as any).args.folderName, "Raw Footage");

  const l0 = parseSlashCommand("/loop");
  assert.equal((l0 as any).args.markInMs, null);
  assert.equal((l0 as any).args.markOutMs, null);
  const l2 = parseSlashCommand("/loop 5s 10s");
  assert.equal((l2 as any).args.markInMs, 5000);
  assert.equal((l2 as any).args.markOutMs, 10000);

  const ua = parseSlashCommand("/undo-agent");
  assert.equal((ua as any).name, "undo_agent_task");
  const us = parseSlashCommand("/usage");
  assert.equal((us as any).name, "get_agent_usage");
  const cx = parseSlashCommand("/context");
  assert.equal((cx as any).name, "get_context");
  const dk = parseSlashCommand("/duck");
  assert.equal((dk as any).name, "duck_audio_under_clips");
});

// ── Capability map sanity ─────────────────────────────────────────────────────

test("capability map covers the new domains", () => {
  const ids = new Set(CAPABILITIES.map((c) => c.id));
  for (const id of ["apply_audio_effect", "add_mask", "set_blend_mode", "set_speed_ramp", "apply_text_animation", "set_rgb_curve", "undo_agent_task", "inspect_frame", "create_skill", "set_global_grading"]) {
    assert.ok(ids.has(id), `${id} in capability map`);
  }
});

// ── Vision capability detection ───────────────────────────────────────────────

test("vision detection: gemini/claude/gpt-4o yes, deepseek no; message actionable", () => {
  assert.equal(hasVisionCapability("gemini-2.5-flash"), true);
  assert.equal(hasVisionCapability("claude-sonnet-4-5"), true);
  assert.equal(hasVisionCapability("gpt-4o"), true);
  assert.equal(hasVisionCapability("deepseek-v4-flash"), false);
  assert.equal(hasVisionCapability("big-pickle"), false);
  const msg = visionUnavailableMessage("big-pickle");
  assert.ok(msg.includes("big-pickle"));
  assert.ok(msg.includes("/model"), "points to the fix");
});

test("cost estimation: known pricing computes, unknown returns null", () => {
  const caps = { vision: true, contextWindow: 1_000_000, inputPricePerM: 1.25, outputPricePerM: 5, reasoning: true };
  assert.equal(estimateCostUsd(caps, 1_000_000, 1_000_000), 6.25);
  const unknown = { vision: false, contextWindow: null, inputPricePerM: null, outputPricePerM: null, reasoning: false };
  assert.equal(estimateCostUsd(unknown, 1000, 1000), null);
});
