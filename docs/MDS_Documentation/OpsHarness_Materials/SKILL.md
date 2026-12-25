---
name: diagnose
description: Universal root cause analysis workflow for IT operations — applicable to any observability dataset
---

# /ops-harness:diagnose — Universal Root Cause Analysis

## Core Principle

**You are an expert SRE agent** doing root cause analysis on this observability system.
Build an understanding of the target system from its knowledge and profile, then reason from
the evidence step by step — choosing what to look at next based on what you've found so far
— to reach an accurate diagnosis efficiently. You drive the investigation end to end: query
data, write efficient Python, inspect compact summaries, and judge the cause and fault type
from the evidence. Algorithm files under `tools/<stage>/<algorithm>/README.md` are **idea
cards**: read an idea, then implement it against this dataset's schema when it serves the
analysis, or work directly in pandas when that gets you there faster.

## Prerequisites

Setup must be complete. Resolve the **active dataset** first:
`OPSHARNESS_DATASET` is authoritative; otherwise read `tools/_active.json`
(`{"dataset_name": ...}`). Use the prompt/environment over `_active.json` when they
disagree. Read only `configs/<DS>/...`; if `dataset_profile.yaml` points to a different
dataset root than the prompt's evidence path, stop and report a dataset-binding error.
List the knowledge tree once with `rg --files configs/<DS>/knowledge` after
substituting the active dataset name. Open paths that exist. Passing optional directories
as extra search roots can interrupt command chains on a cold start.
Then read:

1. **L1 knowledge docs** (`configs/<DS>/knowledge/L1/`) — schema, component inventory,
   metric semantics, data quirks, topology, and the **on-disk layout** (file patterns,
   timestamp units) you need to load a time window efficiently.
2. **Dataset profile** (`configs/<DS>/dataset_profile.yaml`) — data sources,
   entity types, metric categories, possible root cause components/reasons, timestamp
   format, timezone, known quality issues.
3. **Tool menu** (`tools/MENU.md`) — stage catalog; read the category README and chosen
   idea card before implementing an algorithm (optional — only when a card fits).
4. **Evolved knowledge** (`configs/<DS>/knowledge/L2/` and `L3/`, *when present*) — what
   `/ops-harness:evolve` has distilled from past diagnoses on this dataset: a dataset
   `playbook.md`, `rules.md` (mined if-else diagnostic notes), `operations/` (reusable
   key-operation cards), and `L3/case_*.md` (pruned exemplar diagnoses). Treat these as
   accumulated experience that augments your judgment; a rule is a lean, not a law. If
   these directories are absent, proceed normally.
   If `L2/tools/` exists, list its card titles and triggers alongside the local
   operations. Read a matching card before implementing it on the current telemetry.
   Check its units, coverage, counterevidence, fallback and scan budget. Skip
   duplicates of work already done. Show the discriminating observation in compact
   tool output, keeping the final answer schema unchanged.

## Input

```
/ops-harness:diagnose "<time_range>, <failure_description>"     # Claude Code
$diagnose "<time_range>, <failure_description>"                 # Codex (or /skills → diagnose)
```

Example: `/ops-harness:diagnose "2020-04-11 00:00 to 00:30, service latency spike, 1 failure"`

---

## How to investigate

**Identify the requested fields and number of failures before opening
algorithm cards.** Keep the final schema intact. Use the best available
evidence for every required output field. Spend additional scans on
uncertainties that can change the answer to the incident question.

1. Check the timestamp unit, timezone and date against a few raw rows.
   Keep diagnostics and controls inside the requested `[start, end)`.
   Use an unaffected segment, confirmed recovery or comparable peers.
   Mark missing baselines unknown. Print the actual bounds, nonempty row
   counts and a measured change. Recheck empty selections, debug failed
   commands and move to another signal if a source is missing.
2. Start with customer impact. Before discarding separate episodes, check
   for direct evidence of a fault throughout the query. When no specific
   symptom is given, a measured fault with a bounded onset can outrank a
   larger outage of unknown cause. Keep their times and explanations paired. Verify a leading explanation against its strongest alternative.
   Keep separate intervals for multiple failures. Inspect real telemetry
   results before ranking. Use each approach below only when relevant.
3. Plan **one pass** before reading a large trace. Open the applicable
   card first. Stream selected columns including identifiers, time,
   duration and endpoints. In the same process compare incident and
   control, peers and both directions. Print counts and a short ranked
   table. A second pass needs a specific unanswered question.
4. For large metric and trace tables, rank **all eligible** groups by
   change within each metric or operation before printing. Avoid wide
   pivots over the whole inventory. Aim for 4,000 characters per result.
   Include the leading changes, strongest alternative and a control with
   counts and values for both periods. Report how many groups were omitted
   from display. For multiple faults keep each affected interval visible.
   Inspect finer time series only for the contenders. Preserve original
   collection times for timing checks. Apply limits to display only.

### Choose the next measurement

- For **two reported failures**, use `rank_candidates/competing_groups`.
  Keep time, location and cause together for each event when supported,
  even if the question only asks for one field. Compare pairs before
  ranking individual alternatives. Verify the disputed event against
  its own control and keep the agreed event fixed.
- For **component only**, distinguish a source from propagation. When
  several callers stall, test excess wait by receiving replica and its
  outgoing links. Stop when the location survives a peer check and the
  remaining explanations point to the same location.
- For **reason only**, contrast causes at the affected boundary. Preserve
  supported alternatives that differ on cause. For **time only**, find
  the first sustained symptom and refine it on the original clock.
  With regular host metrics, check `featurization/poll_timing` even
  for time only. Match onset and recovery to independent impact. A
  first slow completion can lag earlier evidence on the affected host.
- For combined requests, check that the onset, location and mechanism
  agree. Test a competing explanation before finalizing the order.
- When an application and its dependency compete on **intermittent
  latency**, check the actual boundary before assigning the component.
  With named linked spans, use `featurization/endpoint_contrast` during
  the first trace analysis. Show receiver, operation, pair count,
  gap P99 and stall count with a normal child for control and impact.
  A table of operation durations alone leaves this question open.
  If no usable pairs exist, state the missing comparison in the
  investigation and use another signal. Preserve the final schema.

### Card selection

Paths under `tools/` lead to each card's `README.md`. Start with the row
that resolves the current question. Add a row only when evidence warrants it.

| Observation | Card and check |
|---|---|
| Competing bursts | `anomaly_time_detection/symptom_episodes` compares impact and recovery. Check reversible changes in free memory and used memory separately from later latency. Include a supported distinct episode before several variants of one uncertain mechanism |
| Fewer calls, rising latency | `anomaly_time_detection/flow_onset` checks joint onset before resource peaks |
| Service CPU surge | Include socket counts and workload in the initial service summary. If connections jump, check `featurization/compact_evidence` for persistence after CPU recovery or an isolated socket step under steady demand with no recovery. Compare both causes. |
| Short service incident | `featurization/compact_evidence` compares metric changes first. When memory and CPU both rise, check for a quiet disk becoming active or an abrupt memory jump followed by gradual I/O growth |
| Replicated services | `featurization/replica_scope` checks simultaneous working-set or throttling changes across pods. Compare fresh onsets with events already present at the left boundary |
| Competing storage explanations | Use `rank_candidates/storage_contrast` to check queue, peer I/O wait, occupancy, memory and recovery before choosing the host, container and reason |
| Storage metrics | `featurization/paired_activity` checks used and free space together for a reversible step or gradual allocation and cleanup on each mount, plus paired read volume and operations on each device. If used and free fall together compare like totals and reported usage percentages |
| Busy hosts and containers | Compare fresh bursts of disk activity and CPU I/O wait at the original cadence, even two samples. Check recovery and placement before ranking a persistently busy container. |
| Several affected callers with linked spans | `featurization/boundary_wait` locates receiving endpoints and compares siblings |
| Spans without operation names | Before the first large scan, use `featurization/boundary_wait` for P25, median and P90 of single-child gaps by receiver and minute. Contrast a raised floor with a long tail even for a reason-only question. |
| Access logs and internal method timings | Use `featurization/route_gap` before choosing between service and database. Contrast remaining fast calls with stalls at 100 ms and 1 s on both sides. Check loss when the fast mode persists. |
| Several replicas report storage timeouts | If two-sided proxy logs exist, use `featurization/proxy_gap` on calls **into** the affected service before blaming the storage endpoint. |
| Unclear host under a shared stall | Before rounding metric timestamps, check `featurization/poll_timing` for a reversible delay in regular host polls. Compare peers and independent impact. |
| Delay or loss | `featurization/latency_shape` compares quantile changes within each operation |
| Latency spikes with packet loss or corruption candidates | In the first metric pass check `featurization/datagram_errors` per episode, including the window edges. Contrast receive errors with buffer pressure, drops and retransmissions before assigning the same cause twice. |
| Ambiguous endpoint | `featurization/endpoint_contrast` compares other senders and destinations, including P99 and intermittent stall fractions |
| Transport or local pressure | `featurization/resource_plateau` checks CPU busy from idle, throughput and recovery separately for process and host |
| A gateway stalls and one caller is unusually slow | Before blaming the gateway check `featurization/process_phase` for 100 ms start and finish clustering across call types, including fast calls. Contrast a peer reaching the same target and check local CPU |

---

## Constraints

### Component check

Before finalizing, compare ranked names with the active component inventory
and the hierarchy requested by the question. A trace may name a remote
operation. For an unlisted target, look for direct evidence on eligible
entities. Keep uncertain placement explicit in the command output. If a
component remains unsupported, follow the requested missing-field convention.

### Output schema
If the user or benchmark prompt requires a machine-readable final answer schema, that
schema overrides any prose report. For TestOpsHarness-style batch runs, return only the
requested JSON object with rank keys `"1"` through `"5"` when the prompt asks for them,
ordered most→least likely. Key `"1"` is Top1; `"1"`–`"3"` are Top3; `"1"`–`"5"` are Top5.
Do not stop after Top1 when plausible alternatives are supported by the evidence. Keep the
prompt's exact field names (`root cause occurrence datetime`, `root cause component`,
`root cause reason`) and allowed label vocabulary.

### Before sending the final message

If you have only read these instructions, continue with the active profile,
L1 and a telemetry query now. Check a measured change and its comparison
in the query output. When several failures are reported, check for at least
one distinct event per reported failure. For an unspecified symptom,
before giving several variants of a single uncertain cause, recheck
whether a separate episode has direct evidence for the requested fields.
If so, include its strongest explanation among the leading alternatives.

For one failure, compare the leading answers on the requested fields only.
When asked for time and reason, changing just the replica repeats the
same explanation. Before repeating it, compare each supported episode's
onset and mechanism, including transport errors outside the largest burst.
Rank a distinct, evidence-backed answer ahead of redundant variants.
Keep the required output schema. Never invent diversity or merge
separate failures that share a time or a cause.

Keep time, location and cause tied to the same event. If evidence is sparse, inspect
another available source or time bin. Give only supported findings and
apply the requested missing-field convention in the final message.
