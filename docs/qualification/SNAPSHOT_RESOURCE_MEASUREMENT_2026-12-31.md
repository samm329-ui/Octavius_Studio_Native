# Snapshot and resource measurement

## Changes

Snapshot builds now record lock acquisition wait, clone time and time holding the Store lock separately. Lock wait includes the project lifecycle gate. Fenced single and batch edits record Store wait and hold durations. The existing preview performance snapshot exposes recent p50, p95 and maximum values under `snapshot_diagnostics.phase_us`. Build attempts are cumulative.

Published snapshots are observed through weak handles. `live_published` counts snapshot objects still held by the cache or readers, including retired snapshots. It does not count temporary still-render snapshots or measure their bytes. Replacing a published snapshot releases retired resources after leaving both the cache and Store locks. No project structural sharing was introduced.

Resource telemetry samples now include tracked bytes and estimated work reservations. The background value is a subset of all work reservations. These estimates can overlap tracked allocations as a job progresses, and neither value measures total process RAM or VRAM. The summary and export also expose the current live snapshot count and reservation totals.

## Qualification

1. Use a release desktop build with representative small and large projects. Start resource telemetry and reset preview performance samples before each run.
2. Record idle, playback, repeated timeline edits, rapid scrubbing, and playback with audio analysis and export. Repeat each scenario with the same media and hardware.
3. Collect `octavius_preview_perf_snapshot` and `octavius_resource_telemetry_export` during and after each run. Compare snapshot clone and hold p95 with edit wait p95, build frequency, process private memory and tracked memory over time. Capture the live snapshot count at the same checkpoints. It is an instantaneous count.
4. Check whether private memory rises without corresponding tracked allocations or reservations. The project clone is not currently included in the tracked subsystem totals. Investigate untracked growth before changing admission or introducing sharing.
5. Verify that edits, project switching, playback and export remain correct under concurrent load. Only consider structural sharing if measured lock stalls or retained snapshots materially affect the workload.

The instrumentation is not a new desktop performance result. The combined-workload run and memory attribution remain outstanding.

## Project payload and workload attribution

Request `octavius_preview_perf_snapshot` with `includeProjectMemory: true` to obtain `project_memory_estimates`. The report follows the distinct project Arcs created by the snapshot builder and labels them active, retired, building or otherwise retained. The size is a partial estimate of owned payload, including known string capacities and container entries. It excludes allocator overhead, spare hash-table capacity, some nested fields and renderer, decoder, font and GPU resources. It is not a measured process-memory delta. The scan runs on a blocking worker only when requested. Capturing the report briefly extends the inspected projects' lifetimes.

Resource samples now include workload admission counts, active job counts, estimated reserved bytes, peaks and denials for preview warming, preview baking, export, waveform analysis and Audio Lab. Attempts and denials count admission calls, including retries. Existing shared admission limits and cancellation behavior remain unchanged. Workload estimates may overlap tracked allocations. Untagged callers may still contribute to the overall reservation total.

Compare these values with process private bytes during concurrent workloads. The project estimate is diagnostic only and does not enter the resource ceiling. Actual allocator overhead, GPU residency and decoder process memory require separate attribution.

The preview tracker begins after the project clone finishes. It does not include the live Store project or in-progress clone allocations. Export now separately reports queued and running frozen-project payload estimates. `claim_next_export` transfers the queued request to the worker without cloning its project. Enable `OCTAVIUS_EXPORT_MEMORY_DIAGNOSTICS=1` to calculate the partial export payload estimates. See the export ownership and workload qualification report for the measured scope and limitations.

The headless mock command registry excludes three commands that require the concrete desktop runtime. Their production registrations remain enabled. Desktop qualification must cover these commands.
