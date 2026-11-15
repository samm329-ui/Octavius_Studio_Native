/**
 * easing-parity — compiled Rust wasm vs Rust authority, locked by the committed
 * fixture `rust/export/tests/fixtures/easing-golden.json`.
 *
 * The fixture is generated from `ner_curves::easing::evaluate_preset`
 * (`cargo run --manifest-path rust/export/Cargo.toml -p ner-curves --example
 * dump_easing_golden`). If the TS twin or the Rust authority drifts, this
 * suite fails — it is the §1.15 lock the audit found missing.
 */
import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { evaluatePreset } from "../src/features/editor/curves/easing-wasm";
import { EASING_PRESETS, getPreset } from "../src/features/editor/curves/easing-catalog";

const here = dirname(fileURLToPath(import.meta.url));
const FIXTURE = resolve(here, "../../../rust/export/tests/fixtures/easing-golden.json");

const fixture = JSON.parse(readFileSync(FIXTURE, "utf8")) as {
  version: number;
  grid: number[];
  presets: { id: string; params?: Record<string, number>; values: number[] }[];
};

const SAMPLES: { id: string; params?: Record<string, number>; values: number[] }[] = [];
for (const entry of fixture.presets) {
  SAMPLES.push(entry);
}

describe("easing: RS↔TS parity fixture", () => {
  it("fixture covers every catalog preset exactly once (plus alt-param sets)", () => {
    for (const p of EASING_PRESETS) {
      const hits = fixture.presets.filter((e) => e.id === p.id);
      assert.ok(hits.length >= 1, `fixture must contain ${p.id}`);
    }
  });

  it("every fixture row matches the twin to ≤ 1e-6", () => {
    for (const entry of SAMPLES) {
      assert.equal(entry.values.length, fixture.grid.length, `${entry.id} values length`);
      for (let i = 0; i < fixture.grid.length; i++) {
        const u = fixture.grid[i];
        const want = entry.values[i];
        const got = evaluatePreset(entry.id, entry.params, u);
        assert.ok(
          Math.abs(got - want) <= 1e-6,
          `${entry.id}${entry.params ? "(alt params)" : ""}@u=${u}: got=${got} fixture=${want} (δ=${Math.abs(got - want)}) — regenerate the fixture only when formulas intentionally change (and bump both sides)`
        );
      }
    }
  });

  it("grid covers the full [0, 1] range including exact endpoints", () => {
    assert.equal(fixture.grid[0], 0);
    assert.equal(fixture.grid[fixture.grid.length - 1], 1);
  });

  it("the params in the fixture are exactly the params the twin reads", () => {
    for (const entry of fixture.presets) {
      if (!entry.params) continue;
      const preset = getPreset(entry.id);
      assert.ok(preset, `${entry.id} must exist in the catalog`);
      const declaredKeys = new Set(preset!.params.map((d) => d.key));
      for (const key of Object.keys(entry.params)) {
        assert.ok(declaredKeys.has(key), `fixture param "${key}" of ${entry.id} is not declared in the catalog`);
      }
    }
  });
});
