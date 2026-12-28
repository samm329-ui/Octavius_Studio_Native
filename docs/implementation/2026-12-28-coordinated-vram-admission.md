# Coordinated VRAM admission and backpressure

Date: 2026-12-28

## Problem

Preview and export create independent GPU executors. Each executor had local
texture-pool and last-good-media byte caps, but no shared ceiling for the
process's actual VRAM. A frame could therefore allocate its working surfaces
while the other executor was already below its own limit, and the sum could
exceed the per-process budget reported by DXGI. Repeated frame work could
degrade into device contention rather than fail at a defined boundary.

## What changed

### One process-wide admission policy

`ner_protocol::vram` now owns the shared admission state:

- The desktop shell publishes DXGI's per-process `Budget` and `CurrentUsage`
  every 500 ms. This monitor is always on; it does not depend on the opt-in
  resource-telemetry sampler.
- The admission ceiling is 7/8 of the published process budget, leaving
  headroom for driver, presentation and sampling-lag allocations.
- The admission base is `max(sampled CurrentUsage, tracked GPU caches)`. The
  tracked caches are the texture pool, last-good media textures, and readback
  ring. This avoids counting the same allocation twice while catching growth
  that occurred after the last sample.
- Each large graph execution obtains a lease for an estimate of its peak
  incremental working set. Preview and export use the same gate, so an export
  cannot allocate past the budget while preview is busy.
- The frame estimate includes the graph's working surfaces, the composite
  accumulator, pass scratch targets and the output. A readback-capable path
  adds the output readback buffer. Persistent caches stay in the base and are
  not leased twice.
- A lease is held until execution (and, where applicable, readback) finishes.

### Bounded backpressure and exhaustion

When a frame cannot immediately obtain a lease, the executor first drops its
own reclaimable caches (texture pool and last-good media) and retries. It then
waits at most 200 ms for another consumer to release VRAM or for a fresh sample.
There is no unbounded queue and no retry loop outside that bound.

On final denial the frame fails with an explicit `VRAM admission denied` error
that reports the requested bytes, budget, sampled usage, tracked accounting and
outstanding leases. Behaviour is then defined by the existing renderer policy:

- RGBA8 preview falls back to the CPU renderer.
- The FP16 quality profile does not silently downgrade and returns the error.
- Export returns the error to the job rather than continuing to allocate.

Until a platform budget is published, admission remains advisory but still
tracks reservations for diagnostics. This preserves non-Windows and
driver-without-budget behaviour instead of treating an unknown budget as zero.

## Files

- `rust/export/crates/protocol/src/vram.rs`
- `rust/export/crates/protocol/src/lib.rs`
- `rust/export/crates/protocol/src/resource_pressure.rs`
- `rust/export/crates/gpu/src/executor/core.rs`
- `apps/desktop/src-tauri/src/preview_perf.rs`
- `apps/desktop/src-tauri/src/app.rs`

## Evidence

| Check | Result |
| --- | --- |
| `cargo check -p ner-protocol` | Pass (`CARGO_EXIT=0`) |
| `cargo test -p ner-protocol vram::tests` | 5 passed, 0 failed |
| `cargo check -p ner-gpu` | Pass (`CARGO_EXIT=0`) |
| `cargo check` in `apps/desktop/src-tauri` | Pass (`CARGO_EXIT=0`) |

The unit tests cover unknown-budget advisory mode, sampled-usage accounting,
concurrent lease exclusion, bounded waiting with release wake-up, and inclusion
of tracked GPU caches in the same ceiling.

A workspace-wide `cargo fmt --all -- --check` was not used as a gate because it
reports pre-existing formatting drift in unrelated files.
