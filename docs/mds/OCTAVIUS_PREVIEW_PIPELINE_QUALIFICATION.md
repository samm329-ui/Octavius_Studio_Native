# OCTAVIUS — Preview Pipeline Qualification

Status: **framework + instrumentation in place; no end-to-end qualification
run has been executed and signed off in this checkout.** Nothing in this
document is a support claim for a specific media format or performance level.

## 1. Pipeline stages and what MDS measures

```text
Decoder (me-decode)
  └─ reader_decode / reader_decode_error / reader_publish   (sh-preview-cache)
        └─ ring_publish                                     (sh-preview)
              └─ delivery_take                              (sh-delivery)
                    └─ frame_stream_send / frame_stream_ack (sh-delivery)
                          └─ frontend presentation / IPC    (fe-bridge / ipc)
```

| Stage | Event (kind) | Identity carried | Measured fields |
|---|---|---|---|
| Reader decode | `frame_stage` `reader_decode` | frame_index, generation, revision | `decode_us`, bytes, queue length (in `output_id`/detail) |
| Reader decode error | `error` `reader_decode_error` | frame_index | error text, `error_class = media_decode` |
| Reader publish | `frame_stage` `reader_publish` | frame_index, generation, revision | `decode_us`, published bytes |
| Ring publish | `frame_stage` `ring_publish` | frame_index, generation, revision, pts_us | `ring_seq`, `slot`, pixel source |
| Delivery take | `frame_stage` `delivery_take` | frame_index, generation, revision, pts_us | `ring_seq`, `slot`, `coalesced` count |
| Frame stream send | `frame_stage` `frame_stream_send` | frame_index, generation, revision, pts_us | wire bytes (`payload_bytes`), `copy_us`, `send_us`, outcome, error class |
| Frame stream ack | `frame_stage` `frame_stream_ack` | stream sequence | kind (fetched/upload), released count, inflight remaining |
| Frontend IPC | `ipc` (frontend client) | trace/span from dispatch | round-trip duration, payload bytes estimate, outcome |

Frame identity is preserved across all stage events so a single frame can be
reconstructed through the pipeline by `(frame_index, generation, revision)`
and `pts_us`, and correlated to the user action that caused it through the
trace/span fields where explicit handoff exists.

## 2. Failure classification

| Symptom | Evidence required | Finding class |
|---|---|---|
| Decode failure | `reader_decode_error` event | `CONFIRMED_DEFECT` |
| Frame dropped/coalesced repeatedly | `delivery_take` `coalesced` counts + missing frame indices | `MEASURED_BOTTLENECK` / `POTENTIAL_ISSUE` |
| Frame stream backpressure/dead channel | `frame_stream_send` outcome `error`/`skipped` + inflight bytes | `CONFIRMED_DEFECT` (error) / `MEASURED_BOTTLENECK` |
| High stage latency | p95 above frame-path threshold (33.3 ms) with ≥5 samples | `MEASURED_BOTTLENECK` |
| Visual mismatch | `VISUAL MISMATCH` from expected-vs-actual visual record | `VISUAL MISMATCH` |
| No frames observed | zero frame stage events while preview expected | `UNVERIFIED` (not a defect claim) |

## 3. Existing supporting telemetry (reused, not duplicated)

* `preview_perf` stage timings and frame samples (existing pipeline);
* `preview_diag` delivery counters (existing);
* OAMR aggregate memory categories (existing `ner_protocol::resource_pressure`).

MDS records its own typed events alongside these; it does not replace them and
adds no GPU readbacks.

## 4. Qualification procedure

1. Start an MDS session in `active` profile (optionally arm a Deep window).
2. Import/open a real sample file, place it on the timeline, play preview for
   a bounded period, seek, and pause.
3. Take a visual-state snapshot for the program monitor (and any expected
   properties).
4. Stop the session; read `analysis/latency_breakdown.json`,
   `analysis/pipeline_graph.json`, `analysis/visual_mismatches.json` and
   `reports/MASTER_SESSION_REPORT.md`.
5. Verify: every displayed frame has a reader → ring → delivery → stream
   chain; no unexplained gaps; stage latencies within the intended budget for
   the target hardware; no visual mismatches; dropped/overflow counters zero
   or explained.

## 5. Current qualification state

* Stage instrumentation and analysis exist and are unit-tested (core crate
  tests + synthetic self-check).
* No manual real-editor preview session has been recorded and reviewed yet.
* `visual/frame_sequences/` and `visual/selected_frames/` are reserved
  directories; per-frame pixel sequences are not written automatically (no GPU
  readbacks). Pixel evidence must come from actual RGBA buffers via the Rust
  pipeline or bounded 2D-canvas sampling.
* Result: **NOT YET QUALIFIED** — do not cite preview correctness or preview
  performance as verified.
