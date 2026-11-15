import test from "node:test";
import assert from "node:assert/strict";

import {
  effectVisualization,
} from "../src/features/editor/panels/components/effect-visualization";

test("effectVisualization mapping covers reference stack and adopted effects", () => {
  const referenceStack = [
    "amplify-gain",
    "normalize",
    "loudness-normalize",
    "bass-treble",
    "parametric-eq",
    "graphic-eq",
    "compressor",
    "tube-compressor",
    "limiter",
    "noise-reduction",
    "pitch-shift",
    "multitap-delay",
    "reverb",
    "analog-delay",
    "multiband-compressor",
    "scientific-filter",
    "standalone-filter",
    "de-click",
    "dereverb",
    "de-esser",
    "de-hum",
    "stereo-tools",
    "channel-mixer",
  ];

  for (const kind of referenceStack) {
    const viz = effectVisualization(kind);
    assert.ok(viz !== undefined, `Effect ${kind} should have a defined visualization mapping`);
    // Each of the primary visual effects must have an active graph
    if (["parametric-eq", "graphic-eq", "scientific-filter", "standalone-filter"].includes(kind)) {
      assert.equal(viz?.type, "eqCurve");
    }
    if (["compressor", "tube-compressor", "limiter", "multiband-compressor"].includes(kind)) {
      assert.equal(viz?.type, "dynamicsCurve");
    }
    if (kind === "reverb") {
      assert.equal(viz?.type, "reverbSpatial");
    }
    if (kind === "de-click") {
      assert.equal(viz?.type, "localWaveform");
    }
  }
});

// The curve/transfer MATH assertions that used to live here were ported to
// Rust — see rust/export/crates/audio/src/probe.rs (the single authority the
// effect cards now consume through the native `effect_curve` probe):
// peaking_six_db_at_f0, lowpass_minus_three_db_at_cutoff,
// lowshelf_boosts_lows_only, cascade_sums_in_db, nyquist_clamp_stays_finite,
// graphic_eq_flat_is_zero_and_bands_localized, tube_compressor_soft_knee,
// dehum_notches_fundamental_and_harmonics, deesser_attenuates_center_only,
// compressor_linear_below_knee, limiter_gate_expander_transfers,
// waveshaper_bounded_and_odd, effect_curve_*.

