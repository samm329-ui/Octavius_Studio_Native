// Run from apps/editor-ui with: node --import tsx scripts/bench-playhead-subscriptions.ts
// Synthetic store benchmark. This does not measure WebView2 or React commits.
import { performance } from "node:perf_hooks";
import { EngineStoreClass } from "../src/features/editor/engine/engine-core";

for (const skipped of [0, 100, 500, 1000]) {
  const store = new EngineStoreClass();
  let wakes = 0;
  for (let i = 0; i < skipped; i++) {
    store.subscribe(() => { wakes++; }, { skipPlayhead: true });
  }
  for (let i = 0; i < 8; i++) store.subscribe(() => { wakes++; });
  const run = () => {
    for (let i = 0; i < 5000; i++) {
      store.dispatch({ type: "SET_PLAYHEAD", payload: { timeMs: 1 + i % 9000 } }, { skipHistory: true });
    }
  };
  run();
  const samplesMs: number[] = [];
  for (let i = 0; i < 7; i++) {
    const start = performance.now();
    run();
    samplesMs.push(performance.now() - start);
  }
  samplesMs.sort((a, b) => a - b);
  console.log(JSON.stringify({ skipped, eligible: 8, ticks: 5000, medianMs: samplesMs[3], samplesMs, wakes }));
}
