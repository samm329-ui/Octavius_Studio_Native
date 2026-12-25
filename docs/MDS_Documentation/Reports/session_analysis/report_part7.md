## 6. Unverified

1. **Causal reconstruction across frame production/delivery/ack/decode/rendering/audio/cache/pressure** — cannot be inferred without `parent_span_id` links. Pipeline graph is empty; no edges means no causal chain can be asserted.

2. **Queue/backpressure/frame-latency analysis** — no computations exist in the analysis pipeline. `frame_stream_send`/`ack` timings are captured at the frame stage but not consumed for backpressure or latency analysis.

3. **Audio drift calculation / A/V sync** — only `audio_event_count` exists with `PARTIAL` note; no A/V drift timestamps, no sync events, no drift rate calculation.

4. **Visual state reconstruction** — zero visual records in session; `record_visual_state` code path exists but was not triggered in this run (static frontend path used instead of interactive preview).

5. **Frontend event generation** — static bundle `apps/editor-ui/out` lacks MDS client markers; real backend-only session correctly shows zero frontend/visual records. Whether frontend MDS client would generate events during interactive use is unverified.

6. **Perfetto flow/table generation** — zero flow table rows because all events have `parent_span_id=0`. No instant events; `ph=X` only for span-like kinds. Metadata event (`octavius_mds_metadata`) is present but ignored by Perfetto's queryable `metadata` table.

7. **OpsHarness RCA execution** — not actually executed. PyPI package absent (404); setup requires interactive `/ops-harness:setup` pipeline; only exported bundle analyzed structurally.

8. **Missing `data_manifest.json`** — prior qualification reports claimed it generated, but actual OpsHarness export has no `data_manifest.json`. `write_manifest` dead code.

9. **Static frontend bundle predates MDS** — `apps/editor-ui/out` last modified Dec 20, 2026; MDS client code exists in source but static build predates it. Frontend events unverified for live sessions.

10. **Synthetic/unit-test fixtures cited as real behavior** — must distinguish MDS test fixtures from actual application runtime observations.

**Evidence**: Source audit, Perfetto export analysis, real session artifact inspection, OpsHarness bundle analysis