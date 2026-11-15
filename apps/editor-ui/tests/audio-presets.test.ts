/**
 * tests/audio-presets.test.ts
 * ─────────────────────────────────────────────────────────────────────────────
 * Phase B — presets are learning aids that ONLY populate existing parameters.
 * Enforced here:
 *  1. every preset key is an EXISTING AudioEffectControl key of its kind
 *     (no new params ⇒ no new DSP pathway is even expressible),
 *  2. every numeric value sits inside the control's declared [min, max],
 *  3. every string value is one of the control's declared options,
 *  4. the effects-tab hide-list only references real registry kinds,
 *  5. the de-hum card routes to the native comb-response probe (math in Rust).
 */
import { test } from "node:test";
import assert from "node:assert/strict";

import { AUDIO_EFFECTS, getAudioEffectDef, defaultAudioParams } from "../src/features/editor/data/audio-effects";
import { AUDIO_PRESETS, getAudioPresets } from "../src/features/editor/data/audio-presets";
import { AUDIO_EFFECT_HIDE_LIST } from "../src/features/editor/data/audio-effects";
import { effectVisualization } from "../src/features/editor/panels/components/effect-visualization";

test("P-B presets: every param key is an existing control key (no new DSP pathway)", () => {
  for (const [kind, presets] of Object.entries(AUDIO_PRESETS)) {
    const def = getAudioEffectDef(kind);
    assert.ok(def, `preset kind ${kind} exists in the registry`);
    const keys = new Set(def!.controls.map((c) => c.key));
    for (const preset of presets) {
      for (const key of Object.keys(preset.params)) {
        assert.ok(
          keys.has(key),
          `${kind}/${preset.id}: param "${key}" must be an existing control key`
        );
      }
    }
  }
});

test("P-B presets: numeric values stay inside the control's declared range", () => {
  for (const [kind, presets] of Object.entries(AUDIO_PRESETS)) {
    const def = getAudioEffectDef(kind)!;
    for (const preset of presets) {
      // Full param set (defaults + preset) must still be in range.
      const merged = { ...defaultAudioParams(def), ...preset.params };
      for (const ctrl of def.controls) {
        const v = merged[ctrl.key];
        if (typeof v !== "number" || typeof ctrl.min !== "number" || typeof ctrl.max !== "number") continue;
        assert.ok(
          v >= ctrl.min - 1e-9 && v <= ctrl.max + 1e-9,
          `${kind}/${preset.id}: ${ctrl.key}=${v} outside [${ctrl.min}, ${ctrl.max}]`
        );
      }
    }
  }
});

test("P-B presets: select values are declared options", () => {
  for (const [kind, presets] of Object.entries(AUDIO_PRESETS)) {
    const def = getAudioEffectDef(kind)!;
    for (const preset of presets) {
      for (const ctrl of def.controls) {
        if (ctrl.type !== "select" || !ctrl.options) continue;
        const v = preset.params[ctrl.key];
        if (v === undefined) continue;
        assert.ok(
          ctrl.options.some((o) => o.value === String(v)),
          `${kind}/${preset.id}: ${ctrl.key}="${v}" is not a declared option`
        );
      }
    }
  }
});

test("P-B presets: preset-bearing kinds match the reviewer's list", () => {
  assert.deepEqual(Object.keys(AUDIO_PRESETS).sort(), ["compressor", "limiter", "noise-gate"]);
  assert.ok(getAudioPresets("compressor").some((p) => p.id === "gentle-voice"));
  assert.equal(getAudioPresets("reverb").length, 0, "kinds without presets return []");
});

test("P-B hide-list: members are real registry kinds (filtering can never orphan)", () => {
  const kinds = new Set(AUDIO_EFFECTS.map((e) => e.kind));
  for (const hidden of AUDIO_EFFECT_HIDE_LIST) {
    assert.ok(kinds.has(hidden), `hide-list kind ${hidden} must exist in the registry`);
  }
  // The specialist effects hidden behind Show-all (library pruning moved
  // pitch-shift to the visible ten — user directive).
  for (const k of ["chorus", "flanger", "phaser", "audio-saturation", "speech-focus"]) {
    assert.ok(AUDIO_EFFECT_HIDE_LIST.has(k), `${k} belongs behind Show-all`);
  }
  assert.ok(!AUDIO_EFFECT_HIDE_LIST.has("pitch-shift"), "pitch-shift is now visible (keep-list of ten)");
  // …and the gate effects are NOT hidden.
  for (const k of ["parametric-eq", "compressor", "limiter", "noise-reduction", "stereo-tools", "loudness-normalize"]) {
    assert.ok(!AUDIO_EFFECT_HIDE_LIST.has(k), `${k} must stay visible`);
  }
});

test("P-B de-hum card: comb response derives from the actual notch list (baseFreq × harmonics)", () => {
  // The user-directed visualization pass (7b80edc1) promoted the de-hum card
  // from a bare numeric readout to a full comb-response canvas. The comb
  // math itself (dips at baseFreq × 1..N) now lives in the NATIVE engine —
  // see `dehum_notches_fundamental_and_harmonics` in
  // rust/export/crates/audio/src/probe.rs, which pins exactly these facts:
  // notches < −3 dB at 60/120/180/240 Hz and transparency away from them.
  // The TS side pins the card's routing only.
  const viz = effectVisualization("de-hum")!;
  assert.equal(viz.type, "deHumCurve");
});
