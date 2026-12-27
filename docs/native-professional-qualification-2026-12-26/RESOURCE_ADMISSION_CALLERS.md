# Resource admission caller review

**Confirmed** The current source has five `request_memory_admission` call sites in the shell and export crates, excluding the definition and protocol tests. The separate reservation APIs are already used by several owners. These mechanisms have different guarantees.

| Owner | Source and observed contract | Remaining issue |
| --- | --- | --- |
| Preview ring | `preview_pipeline/ring.rs:566-572` requests Essential and discards the outcome. The frame already exists. | This cannot prevent the frame allocation. Global reclamation may run before the stale-generation gate. Measure under pressure and move expensive work off presentation paths where possible. |
| Temporal frame cache | `renderer/src/types.rs:486-509` checks net growth and rejects on a hard-ceiling outcome. | The check does not reserve growth across concurrent owners. The cache has its own eviction. |
| Decoded audio cache | `audio/src/lib.rs:218-243` clones samples before admission, checks a delta under a lock, then reacquires the lock to insert. | Peak allocation precedes admission. A competing insertion can change the replacement delta. Recheck at commit or hold a suitable reservation across allocation and insertion. Preserve reclaimer lock ordering. |
| Matte cache | `mask-intel/src/cache.rs:257-321` includes a shared insertion path that releases its mutex during admission and rechecks growth before commit. | This protects local replacement accounting from races, but an admission result is not a global reservation. Never hold its mutex across a reclaimer that locks the same cache. |
| Background jobs | `preview_render/worker.rs:340`, `preview_loop/warmer_and_rebuilder.rs:229`, `commands/export.rs:1206`, `commands/audio.rs:1684` and `octavius-playback/src/audio_session.rs:1003` use background reservations. | Reservations cover estimates and lifetimes, not all owned allocations or GPU memory. Verify release on cancellation and error. |
| Audio Lab | `commands/audio_lab.rs:158` uses foreground reservation. | Measure estimated against actual peak under concurrent playback and export. |

**Defective** `protocol/src/resource_pressure.rs:990-1018` checks a snapshot and returns an outcome without incrementing a reservation counter. With tracked total 700 MiB, ceiling 768 MiB and two simultaneous 60 MiB requests, both can be admitted against the same snapshot. Combined growth is 120 MiB, exceeding the 68 MiB headroom. The reservation APIs at lines 898-953 use atomic counters and bounded retries. They still operate on estimates and snapshots, so this example is not proof of an OS or VRAM limit breach in a measured run.

**Recommendation** Classify each caller by whether it needs a reservation, an advisory pressure signal, or essential work with an explicit exception. Keep reservation ownership alive until the actual work ends. Reconcile estimates with measured allocations and avoid double-counting during accounting transitions. Keep global reclamation out of audio callbacks and presentation-critical paths. Stress concurrent admissions, cancellation, local eviction and process pressure with the same fixture.

## Native reproduction

`verify-native-admission.rs` ran against the existing Windows debug protocol artifact. Two threads requested 60 MiB each against 700 MiB accounted and a 768 MiB ceiling. A barrier held accounting changes until both decisions returned. Both were admitted and the resulting simulated accounting was 820 MiB. No 120 MiB allocation was made. The same harness verified that a foreground reservation rejects the second request and releases on drop. Exit status was 0.

The linked `libner_protocol-734d7bea687f4c24.rlib` SHA-256 was `DFBA2B8C578B9C078C56398E9526269CF3AE8FB357A49C5F48ED33A02A3BD708`. The current resource_pressure.rs SHA-256 was `18E869701F4DA37FE19565B886167CF4A32AEA82E83470CA9C7BAD5D711063DB`. The prebuilt artifact has no source-build attestation. The current source independently shows the advisory check and atomic reservation mechanisms.
