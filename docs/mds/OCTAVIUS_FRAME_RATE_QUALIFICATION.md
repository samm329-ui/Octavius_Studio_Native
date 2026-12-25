# OCTAVIUS — Frame Rate Qualification

Status: **instrumentation available; no frame-rate qualification run has been
executed in this checkout.** No claim is made about playback smoothness,
frame-rate accuracy, dropped-frame rate or A/V sync on any format.

## 1. What can be measured today

| Quantity | Source | How |
|---|---|---|
| Frame identity and presentation timestamps | `frame_stage` events carry `frame_index`, `generation`, `revision`, `pts_us` | Ring publish, delivery take, frame stream send |
| Frame stage timings | `frame_stream_send` detail `copy_us`, `send_us`; `reader_decode` detail `decode_us`; p50/p95/p99 in analysis | `analysis/latency_breakdown.json` |
| Coalesced/dropped frames | `delivery_take` detail `coalesced`; frame index gaps per generation/revision | Analysis pipeline graph |
| Delivery acknowledgement latency | `frame_stream_ack` (fetched/upload) with inflight remaining | Trace reconstruction |
| Playback runtime activity | Activity state transitions driven by playback tick/lease | `state_transition` events |
| Resource pressure during playback | Adaptive resource samples (CPU, GPU engines, memory, OAMR) | `metrics/samples.jsonl`, `analysis/memory_analysis.json` |
| Audio timing / A-V drift | **Not yet emitted** (no audio timing events in this checkout) | `audio/` subdirs reserved |

## 2. Qualification metrics to report

For each tested file and preview mode, report with evidence references:

* **Delivered frame rate** — frames delivered per wall-clock second during
  playback windows (from frame stage timestamps).
* **Frame pacing** — distribution of inter-frame intervals (p50/p95/p99, max)
  against the source frame-rate interval; count of intervals > 1.5× and > 2×
  the nominal interval.
* **Dropped/coalesced frames** — frames present in ring publish but skipped
  before delivery/stream, per generation/revision.
* **Stage latency** — p50/p95/p99 for decode, ring→delivery, stream copy and
  send, against the frame budget (e.g. 33.3 ms at 30 fps) with insufficient
  sample flags (fewer than 5 samples = `UNVERIFIED`).
* **A/V sync** — requires audio timing instrumentation that does not yet
  exist in MDS; until then A/V sync must be marked `UNVERIFIED`, not assumed.
* **Resource context** — CPU/GPU/memory/pressure tier during the window so
  any deficit can be attributed (application vs dev environment vs hardware
  vs instrumentation vs mixed).

## 3. Failure classification rules

* Recorded error outcomes (`frame_stream_send` error, decode error) →
  `CONFIRMED_DEFECT`.
* p95 latency above the frame-path threshold with enough samples →
  `MEASURED_BOTTLENECK`.
* Repeated coalescing / frame index gaps without an error outcome →
  `MEASURED_BOTTLENECK` or `POTENTIAL_ISSUE` depending on measured budget
  breach; never silently promoted to `CONFIRMED_DEFECT`.
* Fewer than 5 samples for a metric → `UNVERIFIED`.
* A statistical anomaly alone never becomes a confirmed defect.

## 4. Baseline and comparison protocol

Three baselines are required before attributing a cause:

* **A — idle dev environment**: editor open, no playback, no editing.
* **B — active editor**: the scenario under test.
* **C — controlled comparisons**: same scenario with MDS inactive vs
  Baseline/Active/Deep to separate MDS overhead from application cost.

Attribute measured differences to: application, dev environment (Next.js dev
server, TypeScript server, file watchers), hardware (8 GB RAM / GTX 1650 4 GB
/ i5 Windows class), instrumentation, or mixed. Record the environment from
`system_environment.json` (CPU, RAM, GPU/VRAM, processes) and the manifest
configuration so comparisons are reproducible.

## 5. Current state

* Frame stage events, identity, coalescing counts and stage timings exist and
  are covered by synthetic tests.
* No real playback session has been measured; audio timing/A-V drift is not
  yet instrumented.
* Result: **NOT YET QUALIFIED** — treat all frame-rate and A/V sync questions
  as unverified until a recorded session with evidence is reviewed.
