## 2. Confirmed Defects

1. **`output_root` Windows directory name bug** (fixed): Original `format!("octavius-mds-{}-{}-{:?}", pid, version, pkg_name)` inserted literal `"` chars into Windows directory name; fixed in `app.rs` to `std::env::temp_dir().join("octavius-mds-sessions")`

2. **`admission_rejections: 0` hardcoded** (session.rs:233, mds.rs ShellProbe sample()): Admission rejections hardcoded to zero; no actual rejection tracking exists

3. **`system_commit_bytes` mapped from *available commit* (session.rs:213-215)**: `system_commit_bytes: if base.memory.system_commit_available_bytes > 0 { Some(base.memory.system_commit_available_bytes) }` maps from available commit, not committed bytes. Should reflect actual commit usage.

4. **`gpu_dedicated_bytes` is adapter VRAM capacity, not used VRAM** (session.rs:219-221, mds.rs ShellProbe): Uses `base.gpu.dedicated_vram_bytes` which is the adapter's total dedicated VRAM capacity (constant 134217728 = 128 MiB), not currently used VRAM. `extra.gpu_used_vram_bytes` contains actual used VRAM but is only in `extra` section.

5. **`extra.system_committed_bytes` is `ullTotalPageFile` (commit limit), mislabeled** (preview_perf.rs:382): `committed_bytes: status.ullTotalPageFile` is Windows total page file size (commit limit), not "committed bytes (RAM + page file)" as the comment states.

6. **`preview_perf.rs` `read_memory_counters` passes wrong size** (preview_perf.rs:421-429): Calls `GetProcessMemoryInfo` with `counters` as `PROCESS_MEMORY_COUNTERS*` but passes `size_of::<PROCESS_MEMORY_COUNTERS>()` — the old struct size. `PROCESS_MEMORY_COUNTERS_EX` has a `PrivateUsage` field, but with the old size Windows writes zeros, so `PrivateUsage` stays zero. This is the root cause of `extra.processes[].private_bytes` and `extra.self_process.private_bytes` being always 0.

7. **`self_process.thread_count` is logical CPU count** (preview_perf.rs:64, 111): `thread_count: u32` set to `std::thread::available_parallelism()`, which is logical CPU count (8 for this session), not actual thread count.

8. **`self_process.uptime_ms` is CPU time, not elapsed time** (preview_perf.rs:114): `uptime_ms = max(kernel_cpu_ms, user_cpu_ms)` — this is total CPU time consumed, not elapsed wall-clock time since process start.

9. **`self_process.handle_count` is never set** (preview_perf.rs:112): `handle_count: u32` defaults to 0; no code populates it.

10. **`cache_analysis` only `frame_cache` with zero counters** (analysis.rs:592-630): `frame_cache` only supplies `retained_bytes`/`note` with `frames`, `frame_capacity`, `revision`; all hit/miss/eviction counters default to 0 via `..Default::default()`. `hit_miss_available=false` means cache counters are unavailable, not that rate is 0%.

11. **`audio_sync` UNVERIFIED with no audio timing events** (analysis.rs:878-881): Only `audio_event_count` exists with a `PARTIAL` note; no A/V drift calculation or sync events recorded.

12. **`frame_stream_send` has no `duration_ns`; `frame_stream_ack` lacks frame identity** (frame_stream.rs:350, 606, 680): Send detail holds `copy_us`/`send_us` but no `duration_ns`; ack lacks `frame_index`/`revision`/`generation` fields for correlation.

13. **`Outcome::Error` promotion to `CONFIRMED_DEFECT` overbroad** (analysis.rs:751-752): Error outcome automatically promoted to `ConfirmedDefect` without requiring direct error/pixel evidence.

14. **`write_manifest` dead code; `source_schema` unused** (integrations/opsharness.rs:152-153, 246): `write_manifest()` never called in pipeline; `source_schema()` defined but never referenced.

15. **Static frontend `apps/editor-ui/out` predates MDS client** (apps/editor-ui/out/): Contains no MDS markers (`octavius_mds_*`), explaining zero frontend events and visual records in real session.

16. **Perfetto: counter names appear doubled in `args.name`** (Perfetto trace): `"oamr_total_bytes oamr_total_bytes"` — both the event `name` field and the `args` key contribute, causing double naming.

17. **OpsHarness: `logs.csv` empty (header only), no `data_manifest.json`, empty placeholders** (actual export): `_config.json: {}`; `diagnostic_methods.json: {}`; `prepared_layout.md: ""`; `data_manifest.json`: absent despite prior claims.

18. **Pipeline hook call sites exist but were not exercised in this run** (ring.rs:687, delivery.rs:258, reader.rs:341/518, frame_stream.rs:350/606): `on_ring_publish`, `on_delivery_take`, `on_reader_publish`, `on_reader_decode`, `on_reader_decode_error`, `on_frame_stream_ack`, `on_frame_stream_send` all have call sites, but real session only produced `frame_stream_send`/`ack` events — ring/delivery/reader hooks did not execute on the used preview path.

19. **`system_commit_bytes` vs `system_commit_available_bytes` ambiguity** (session.rs, preview_perf.rs, resource_telemetry_platform.rs): `system_commit_bytes` mapped from available commit; `extra.system_committed_bytes` = commit limit; no field for actual committed bytes.

**Evidence for all defects**: Derived from source-level audit of 10+ Rust source files, Perfetto export analysis, and real session artifact inspection.