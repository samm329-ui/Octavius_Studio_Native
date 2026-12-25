## 4. Resource Anomalies

1. **`gpu_dedicated_bytes` constant 134217728 (128 MiB)** — adapter dedicated VRAM capacity, does not reflect actual used VRAM. Used VRAM only in `extra.gpu_used_vram_bytes` (e.g., 10067968 = ~9.6 MiB in last sample).

2. **`gpu_shared_bytes` constant 4209512448 (~3.92 GiB)** — shared GPU memory, constant across all samples.

3. **`extra.system_committed_bytes=20882083840`** (~19.4 GiB) — Windows `ullTotalPageFile` (commit limit). This is the maximum commit possible, not currently committed bytes.

4. **`extra.hard_ceiling_bytes=841902489`** (~800 MiB) and **`extra.soft_ceiling_bytes=561268326`** (~535 MiB) — headroom thresholds for pressure level calculation.

5. **`oamr_total_bytes` varies across subsystems** — decoder_memo, gpu_texture_pool, gpu_held_media, frame_cache, audio_session, readback_ring, preview_ring, temporal_frame_cache, decoded_audio_cache, matte_cache, reader_queue, frame_stream_inflight, preview_tap, delivery_held_frame. Peaks tracked in `cache_max_retained`.

6. **`processes` and `self_process.private_bytes` all 0** — root cause: `read_memory_counters` in `preview_perf.rs` passes wrong `GetProcessMemoryInfo` struct size, so `PrivateUsage` always 0.

7. **`extra.processes[].private_bytes` and `extra.self_process.private_bytes` all 0** — same root cause as #6.

8. **`oamr_subsystems` tracks per-subsystem byte counts** — 15 subsystems with byte totals, enabling granular resource pressure analysis when counters are available.

9. **RSS baseline 169680896 → current 188346368, peak 189259776** — normal memory growth pattern during 29.872s session.

10. **Private bytes baseline 121303040 → current 145219584, peak 170688512** — normal private heap growth.

**Evidence**: Full metrics inspection; 16 samples with RSS/private/available/commit/GPU fields