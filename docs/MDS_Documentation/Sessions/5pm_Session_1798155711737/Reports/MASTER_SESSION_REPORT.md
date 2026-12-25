# Octavius MDS — Master Session Report

- **Session ID:** `1a2aa6eb4f9-5460-1`
- **Scenario:** `octavius-studio-auto`
- **Status:** finalized
- **Started:** 2026-12-24T23:41:51.737Z (1798155711737 ms)
- **Stopped:** 2026-12-24T23:57:14.010Z
- **Duration:** 922.273 s
- **Schema:** event v1 / artifact v1
- **Environment:** windows x86_64 | repo HEAD `fad4551e5512343311dc182cf80d8d4dfaf72354` branch `production-readiness` | build `debug` | app 0.1.0 | protocol 1.0
- **Config profile:** active | auto_idle_throttle=true | buffer_capacity=1024

## 1. Session Timeline & Activity

- Events parsed: **10721** across 482 trace(s); spans: 482
- State transitions: 276 (genuine idle transitions: 275)
- Events by kind: `{"command":521,"frame_stage":9924,"state_transition":276}`
- Outcomes: `{"ok":10716,"rejected":5}`

## 2. Subsystem Activity

| Subsystem | Events |
|---|---|
| `pb-engine` | 191 |
| `sh-delivery` | 7426 |
| `sh-preview` | 2498 |
| `sh-runtime` | 606 |

Coverage status for all 44 regions is in `subsystem_registry.json`; partial coverage is explicitly marked there.

## 3. Pipeline Dependency Graph

No explicit causal edges (`parent_span_id`) were recorded in this session.

## 4. Latency Breakdown (top operations)

| Subsystem | Operation | Samples | Mean | p50 | p95 | Max | Confidence |
|---|---|---|---|---|---|---|---|
| `sh-runtime` | `dispatch:SET_ZOOM` | 11 | 21.556ms | 22.471ms | 26.319ms | 26.319ms | low_sample_count |
| `sh-runtime` | `dispatch:SET_TOOL` | 11 | 15.910ms | 15.552ms | 22.578ms | 22.578ms | low_sample_count |
| `sh-runtime` | `dispatch:LINK_CLIPS` | 1 | 21.427ms | 21.427ms | 21.427ms | 21.427ms | low_sample_count |
| `sh-runtime` | `dispatch:SET_FPS` | 1 | 20.063ms | 20.063ms | 20.063ms | 20.063ms | low_sample_count |
| `sh-runtime` | `dispatch:ADD_MEDIA_ASSET` | 2 | 17.300ms | 14.792ms | 19.809ms | 19.809ms | low_sample_count |
| `sh-runtime` | `dispatch:APPLY_TRANSITION` | 5 | 17.541ms | 16.834ms | 19.686ms | 19.686ms | low_sample_count |
| `sh-runtime` | `dispatch:APPLY_EFFECT` | 2 | 19.360ms | 19.048ms | 19.673ms | 19.673ms | low_sample_count |
| `sh-runtime` | `dispatch:REMOVE_TRANSITION` | 3 | 16.419ms | 16.146ms | 18.732ms | 18.732ms | low_sample_count |
| `sh-runtime` | `dispatch:ADD_UPLOAD` | 2 | 17.008ms | 15.620ms | 18.396ms | 18.396ms | low_sample_count |
| `sh-runtime` | `dispatch:SET_CANVAS` | 1 | 18.216ms | 18.216ms | 18.216ms | 18.216ms | low_sample_count |
| `sh-runtime` | `dispatch:SET_FONTS` | 1 | 18.194ms | 18.194ms | 18.194ms | 18.194ms | low_sample_count |
| `sh-runtime` | `dispatch:UNLINK_CLIPS` | 1 | 17.081ms | 17.081ms | 17.081ms | 17.081ms | low_sample_count |
| `sh-runtime` | `dispatch:SPLIT_CLIP` | 6 | 1.275ms | 0.979ms | 2.529ms | 2.529ms | low_sample_count |
| `sh-runtime` | `dispatch:RESOLVE_OVERWRITE` | 2 | 0.881ms | 0.354ms | 1.409ms | 1.409ms | low_sample_count |
| `sh-runtime` | `dispatch:TRIM_CLIP_EDGE` | 85 | 0.346ms | 0.230ms | 0.918ms | 1.517ms | ok |

Percentiles with fewer than 20 samples are flagged `low_sample_count`; p99 is only reported at >= 20 samples.

## 5. Queue, Backpressure & Event Loss

```json
{
  "avg_flush_ns": 66122,
  "bytes_per_event": 474,
  "bytes_written": 5082821,
  "collector_overhead_ns": 89237979200,
  "collector_overhead_ratio_of_wall": 0.09675874627144024,
  "collector_ticks": 1771,
  "controlled_comparison": "not_performed",
  "events_dropped": 11,
  "events_written": 10721,
  "flush_count": 1771,
  "max_flush_ns": 11385300,
  "note": "Collector overhead is measured on the background collector thread; controlled enabled/disabled comparison was not performed in this session. Frame-path overhead is bounded by an atomic check + non-blocking try_push when active.",
  "schema": "octavius.mds.overhead/1"
}
```

## 6. Memory Timeline

```json
{
  "admission_rejections_delta": 0,
  "gpu_dedicated_bytes": {
    "baseline": 134217728,
    "current": 134217728,
    "delta": 0,
    "mean": 134217728,
    "min": 134217728,
    "peak": 134217728,
    "samples": 737
  },
  "note": "OAMR totals are subsystem-accounted retained bytes; they are NOT added to OS process RSS (overlapping categories must not be summed as physical memory).",
  "oamr_growth_bytes_per_min": 6896283.550555155,
  "oamr_subsystems_last": {
    "audio_session": 73059168,
    "decoder_memo": 5635680,
    "delivery_held_frame": 3394692,
    "frame_stream_inflight": 1026072,
    "gpu_held_media": 24796992,
    "gpu_texture_pool": 2254272,
    "preview_ring": 1131564,
    "preview_tap": 2263128
  },
  "oamr_subsystems_peak": {
    "audio_session": 85254552,
    "decoder_memo": 94679424,
    "delivery_held_frame": 3394692,
    "frame_stream_inflight": 3394908,
    "gpu_held_media": 24796992,
    "gpu_texture_pool": 18034176,
    "preview_ring": 1131564,
    "preview_tap": 2263128
  },
  "oamr_total_bytes": {
    "baseline": 0,
    "current": 105754968,
    "delta": 105754968,
    "mean": 118490481,
    "min": 0,
    "peak": 212133320,
    "samples": 737
  },
  "pressure_tier_counts": {
    "critical": 14,
    "elevated": 580,
    "normal": 143
  },
  "process_private_bytes": {
    "baseline": 120504320,
    "current": 1370492928,
    "delta": 1249988608,
    "mean": 972757483,
    "min": 120504320,
    "peak": 1586315264,
    "samples": 737
  },
  "process_rss_bytes": {
    "baseline": 171528192,
    "current": 670654464,
    "delta": 499126272,
    "mean": 598390631,
    "min": 143245312,
    "peak": 950255616,
    "samples": 737
  },
  "reclaims_triggered_delta": 186,
  "resource_samples": 737,
  "rss_growth_bytes_per_min": 32548034.048324972,
  "schema": "octavius.mds.memory_analysis/1",
  "system_available_bytes": {
    "baseline": 2389741568,
    "current": 864350208,
    "delta": -1525391360,
    "mean": 1112529999,
    "min": 402599936,
    "peak": 2389741568,
    "samples": 737
  },
  "system_commit_bytes": {
    "baseline": 6879469568,
    "current": 4923060224,
    "delta": -1956409344,
    "mean": 5492911833,
    "min": 4311900160,
    "peak": 6879469568,
    "samples": 737
  }
}
```

## 7. Cache Efficiency

```json
{
  "caches": {
    "frame_cache": {
      "capacity_bytes": 0,
      "hit_miss_available": false,
      "hit_rate": null,
      "latest": {
        "capacity_bytes": 0,
        "evictions": 0,
        "hits": 0,
        "insert_latency_ns": 0,
        "insertions": 0,
        "lock_wait_ns": 0,
        "lookup_latency_ns": 0,
        "misses": 0,
        "name": "frame_cache",
        "note": "frames=0 frame_capacity=60 revision=326",
        "peak_bytes": 0,
        "rejected_admissions": 0,
        "replacements": 0,
        "retained_bytes": 0,
        "shared_refs": 0
      },
      "max_retained_bytes": 0,
      "over_budget": false,
      "peak_bytes": 0,
      "samples": 737
    }
  },
  "note": "Fields unavailable from the source cache are omitted or zero; zero hits/misses with hit_miss_available=false means the cache does not expose counters yet, not a 0% hit rate.",
  "schema": "octavius.mds.cache_analysis/1"
}
```

## 8. CPU / GPU / Child Processes

```json
{
  "child_processes": [
    {
      "name": "ffmpeg.exe",
      "peak_cpu_percent": 0.0,
      "peak_rss_bytes": 17473536,
      "pid": 20776,
      "role": null
    },
    {
      "name": "ffmpeg.exe",
      "peak_cpu_percent": 0.0,
      "peak_rss_bytes": 23752704,
      "pid": 36980,
      "role": null
    }
  ],
  "gpu_engines": {
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.17877511664226955,
      "mean": 0.0022636367991390417,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000F3FD_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000F3FD_phys_0_eng_1_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000F3FD_phys_0_eng_2_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000F3FD_phys_0_eng_3_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000F3FD_phys_0_eng_4_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000F3FD_phys_0_eng_5_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000F3FD_phys_0_eng_6_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000F3FD_phys_0_eng_7_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10516_luid_0x00000000_0x0000F3FD_phys_0_eng_8_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10752_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10752_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10752_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10752_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10752_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10752_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10752_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10752_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10752_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10752_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_10752_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1112_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 1.6269778420893917,
      "mean": 0.005024344970164381,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1112_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1112_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1112_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1112_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1112_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1112_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1112_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1112_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1112_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1112_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11204_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11204_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11204_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11204_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11204_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11204_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11204_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11204_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11204_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11204_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11204_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11552_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11552_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11552_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11552_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11552_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11552_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11552_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11552_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11552_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11552_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11552_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000F449_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000F449_phys_0_eng_10_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000F449_phys_0_eng_11_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000F449_phys_0_eng_12_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000F449_phys_0_eng_1_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000F449_phys_0_eng_2_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000F449_phys_0_eng_3_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000F449_phys_0_eng_4_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000F449_phys_0_eng_5_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000F449_phys_0_eng_6_engtype_Security)\\Utilization Percentage:Security": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000F449_phys_0_eng_7_engtype_VideoEncode)\\Utilization Percentage:VideoEncode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000F449_phys_0_eng_8_engtype_VR)\\Utilization Percentage:VR": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_11840_luid_0x00000000_0x0000F449_phys_0_eng_9_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13796_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13796_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13796_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13796_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13796_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13796_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13796_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13796_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13796_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13796_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13796_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13900_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13900_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13900_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13900_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13900_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13900_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13900_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13900_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13900_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13900_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_13900_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_14748_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_14748_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_14748_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_14748_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_14748_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_14748_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_14748_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_14748_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_14748_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_14748_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_14748_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_16352_luid_0x00000000_0x0000F449_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_16352_luid_0x00000000_0x0000F449_phys_0_eng_10_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_16352_luid_0x00000000_0x0000F449_phys_0_eng_11_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_16352_luid_0x00000000_0x0000F449_phys_0_eng_12_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_16352_luid_0x00000000_0x0000F449_phys_0_eng_1_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_16352_luid_0x00000000_0x0000F449_phys_0_eng_2_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_16352_luid_0x00000000_0x0000F449_phys_0_eng_3_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_16352_luid_0x00000000_0x0000F449_phys_0_eng_4_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_16352_luid_0x00000000_0x0000F449_phys_0_eng_5_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_16352_luid_0x00000000_0x0000F449_phys_0_eng_6_engtype_Security)\\Utilization Percentage:Security": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_16352_luid_0x00000000_0x0000F449_phys_0_eng_7_engtype_VideoEncode)\\Utilization Percentage:VideoEncode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_16352_luid_0x00000000_0x0000F449_phys_0_eng_8_engtype_VR)\\Utilization Percentage:VR": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_16352_luid_0x00000000_0x0000F449_phys_0_eng_9_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_17152_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_17152_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_17152_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_17152_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_17152_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_17152_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_17152_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_17152_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_17152_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_17152_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_17152_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1720_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 16.709749433070186,
      "mean": 0.32618725501313983,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1720_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1720_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1720_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1720_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1720_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1720_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1720_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1720_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1720_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_1720_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_20116_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 3.8588960830492214,
      "mean": 0.033294017818681514,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_20116_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_20116_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_20116_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_20116_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_20116_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_20116_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_20116_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_20116_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_20116_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_20116_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_2152_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_2152_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_2152_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_2152_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_2152_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_2152_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_2152_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_2152_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_2152_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_2152_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_2152_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 26.335636130357877,
      "mean": 2.157496335398142,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000F449_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 2.894592249449378,
      "mean": 0.36566048852858385,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000F449_phys_0_eng_10_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000F449_phys_0_eng_11_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000F449_phys_0_eng_12_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000F449_phys_0_eng_1_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000F449_phys_0_eng_2_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000F449_phys_0_eng_3_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.5183757559646441,
      "mean": 0.04906648501781246,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000F449_phys_0_eng_4_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.003816060496680476,
      "mean": 5.177829710556955e-6,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000F449_phys_0_eng_5_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000F449_phys_0_eng_6_engtype_Security)\\Utilization Percentage:Security": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000F449_phys_0_eng_7_engtype_VideoEncode)\\Utilization Percentage:VideoEncode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000F449_phys_0_eng_8_engtype_VR)\\Utilization Percentage:VR": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_21600_luid_0x00000000_0x0000F449_phys_0_eng_9_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_26968_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_26968_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_26968_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_26968_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_26968_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_26968_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_26968_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_26968_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_26968_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_26968_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_26968_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_33540_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 68.85187292443248,
      "mean": 13.553306408813683,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_33540_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_33540_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.6594413509529804,
      "mean": 0.0008947643839253465,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_33540_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_33540_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_33540_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_33540_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_33540_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_33540_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_33540_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_33540_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_34908_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_34908_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_34908_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_34908_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_34908_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_34908_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_34908_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_34908_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_34908_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_34908_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_34908_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4280_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4280_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4280_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4280_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4280_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4280_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4280_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4280_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4280_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4280_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4280_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4880_luid_0x00000000_0x0000F449_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4880_luid_0x00000000_0x0000F449_phys_0_eng_10_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4880_luid_0x00000000_0x0000F449_phys_0_eng_11_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4880_luid_0x00000000_0x0000F449_phys_0_eng_12_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4880_luid_0x00000000_0x0000F449_phys_0_eng_1_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4880_luid_0x00000000_0x0000F449_phys_0_eng_2_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4880_luid_0x00000000_0x0000F449_phys_0_eng_3_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4880_luid_0x00000000_0x0000F449_phys_0_eng_4_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4880_luid_0x00000000_0x0000F449_phys_0_eng_5_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4880_luid_0x00000000_0x0000F449_phys_0_eng_6_engtype_Security)\\Utilization Percentage:Security": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4880_luid_0x00000000_0x0000F449_phys_0_eng_7_engtype_VideoEncode)\\Utilization Percentage:VideoEncode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4880_luid_0x00000000_0x0000F449_phys_0_eng_8_engtype_VR)\\Utilization Percentage:VR": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4880_luid_0x00000000_0x0000F449_phys_0_eng_9_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.10626138806799049,
      "mean": 0.0020331237235386916,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F3FD_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F3FD_phys_0_eng_1_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F3FD_phys_0_eng_2_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F3FD_phys_0_eng_3_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F3FD_phys_0_eng_4_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F3FD_phys_0_eng_5_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F3FD_phys_0_eng_6_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F3FD_phys_0_eng_7_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F3FD_phys_0_eng_8_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F449_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F449_phys_0_eng_10_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F449_phys_0_eng_11_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F449_phys_0_eng_12_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F449_phys_0_eng_1_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F449_phys_0_eng_2_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F449_phys_0_eng_3_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F449_phys_0_eng_4_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F449_phys_0_eng_5_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F449_phys_0_eng_6_engtype_Security)\\Utilization Percentage:Security": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F449_phys_0_eng_7_engtype_VideoEncode)\\Utilization Percentage:VideoEncode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F449_phys_0_eng_8_engtype_VR)\\Utilization Percentage:VR": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_4_luid_0x00000000_0x0000F449_phys_0_eng_9_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 1.6709171525624609,
      "mean": 0.10905634082388287,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_5212_luid_0x00000000_0x0000E81B_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_5212_luid_0x00000000_0x0000E81B_phys_0_eng_10_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_5212_luid_0x00000000_0x0000E81B_phys_0_eng_1_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_5212_luid_0x00000000_0x0000E81B_phys_0_eng_2_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_5212_luid_0x00000000_0x0000E81B_phys_0_eng_3_engtype_VideoProcessing)\\Utilization Percentage:VideoProcessing": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_5212_luid_0x00000000_0x0000E81B_phys_0_eng_4_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_5212_luid_0x00000000_0x0000E81B_phys_0_eng_5_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_5212_luid_0x00000000_0x0000E81B_phys_0_eng_6_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_5212_luid_0x00000000_0x0000E81B_phys_0_eng_7_engtype_)\\Utilization Percentage:": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_5212_luid_0x00000000_0x0000E81B_phys_0_eng_8_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_5212_luid_0x00000000_0x0000E81B_phys_0_eng_9_engtype_GDI Render)\\Utilization Percentage:GDI Render": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_6820_luid_0x00000000_0x0000F449_phys_0_eng_0_engtype_3D)\\Utilization Percentage:3D": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_6820_luid_0x00000000_0x0000F449_phys_0_eng_10_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_6820_luid_0x00000000_0x0000F449_phys_0_eng_11_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_6820_luid_0x00000000_0x0000F449_phys_0_eng_12_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_6820_luid_0x00000000_0x0000F449_phys_0_eng_1_engtype_LegacyOverlay)\\Utilization Percentage:LegacyOverlay": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_6820_luid_0x00000000_0x0000F449_phys_0_eng_2_engtype_VideoDecode)\\Utilization Percentage:VideoDecode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_6820_luid_0x00000000_0x0000F449_phys_0_eng_3_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_6820_luid_0x00000000_0x0000F449_phys_0_eng_4_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_6820_luid_0x00000000_0x0000F449_phys_0_eng_5_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_6820_luid_0x00000000_0x0000F449_phys_0_eng_6_engtype_Security)\\Utilization Percentage:Security": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_6820_luid_0x00000000_0x0000F449_phys_0_eng_7_engtype_VideoEncode)\\Utilization Percentage:VideoEncode": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_6820_luid_0x00000000_0x0000F449_phys_0_eng_8_engtype_VR)\\Utilization Percentage:VR": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    },
    "\\\\JISHU\\GPU Engine(pid_6820_luid_0x00000000_0x0000F449_phys_0_eng_9_engtype_Copy)\\Utilization Percentage:Copy": {
      "max": 0.0,
      "mean": 0.0,
      "min": 0.0,
      "samples": 737
    }
  },
  "process_cpu_percent": {
    "max": 568.0067001675042,
    "mean": 126.97804833439709,
    "min": 0.0,
    "samples": 736
  },
  "schema": "octavius.mds.resource_summary/1",
  "system_cpu_percent": {
    "max": 113.58637339055797,
    "mean": 55.758073372926326,
    "min": 3.7106446776611697,
    "samples": 736
  }
}
```

## 9. Frame Delivery

```json
{
  "frame_index_regressions_observed": 53,
  "frame_stage_counts": {
    "delivery_take": 2474,
    "frame_stream_ack": 2486,
    "frame_stream_send": 2466,
    "ring_publish": 2498
  },
  "frame_stage_outcomes": {
    "ok": 9924
  },
  "note": "Frame index regressions are NOT treated as defects: loop wrap and seeks legitimately move indices backward. Use generation/revision semantics and PublishRecord classification for ordering conclusions.",
  "schema": "octavius.mds.frame_delivery/1",
  "unique_frame_indices": 1562
}
```

## 10. Audio Synchronization

```json
{
  "reason": "no audio timing events captured in this session",
  "schema": "octavius.mds.audio_sync/1",
  "status": "UNVERIFIED"
}
```

## 11. Visual-State Discrepancies

```json
{
  "mismatched_records": 0,
  "mismatches": [],
  "note": "Mismatches combine DOM/computed-style evidence (lower confidence) and actual rendered pixel-region evidence (higher confidence). CSS alone never proves GPU output.",
  "schema": "octavius.mds.visual_mismatches/1",
  "visual_records": 0
}
```

## 12. Findings

| ID | Class | Subsystem | Title | Confidence |
|---|---|---|---|---|
| MDS-F001 | `POTENTIAL_ISSUE` | sh-runtime | Diagnostic event loss detected | 0.99 |
| MDS-F002 | `UNVERIFIED` | sh-runtime | Insufficient latency samples for sh-runtime::dispatch:LINK_CLIPS | 0.50 |
| MDS-F003 | `UNVERIFIED` | sh-runtime | Insufficient latency samples for sh-runtime::dispatch:SET_FPS | 0.50 |
| MDS-F004 | `UNVERIFIED` | sh-runtime | Insufficient latency samples for sh-runtime::dispatch:ADD_MEDIA_ASSET | 0.50 |
| MDS-F005 | `UNVERIFIED` | sh-runtime | Insufficient latency samples for sh-runtime::dispatch:APPLY_EFFECT | 0.50 |
| MDS-F006 | `UNVERIFIED` | sh-runtime | Insufficient latency samples for sh-runtime::dispatch:REMOVE_TRANSITION | 0.50 |
| MDS-F007 | `UNVERIFIED` | sh-runtime | Insufficient latency samples for sh-runtime::dispatch:ADD_UPLOAD | 0.50 |
| MDS-F008 | `UNVERIFIED` | sh-runtime | Insufficient latency samples for sh-runtime::dispatch:SET_CANVAS | 0.50 |
| MDS-F009 | `UNVERIFIED` | sh-runtime | Insufficient latency samples for sh-runtime::dispatch:SET_FONTS | 0.50 |
| MDS-F010 | `UNVERIFIED` | sh-runtime | Insufficient latency samples for sh-runtime::dispatch:UNLINK_CLIPS | 0.50 |
| MDS-F011 | `UNVERIFIED` | sh-runtime | Insufficient latency samples for sh-runtime::dispatch:RESOLVE_OVERWRITE | 0.50 |
| MDS-F012 | `UNVERIFIED` | sh-runtime | Insufficient latency samples for sh-runtime::dispatch:ADD_CLIP | 0.50 |
| MDS-F013 | `UNVERIFIED` | sh-runtime | Insufficient latency samples for sh-runtime::dispatch:MOVE_CLIP | 0.50 |
| MDS-F014 | `UNVERIFIED` | sh-runtime | Insufficient latency samples for sh-runtime::dispatch:ADD_TRACK | 0.50 |
| MDS-F015 | `RESOURCE_ANOMALY` | rs-oamr | Memory pressure tier 'critical' observed | 0.70 |

### Finding details

- **MDS-F001 [POTENTIAL_ISSUE]** Diagnostic event loss detected — 11 diagnostic events were dropped (overflow=0, lock_contention=11, dropped_bytes=2937). This is a measurement limitation, not an application defect; reduce hot-path event volume or increase buffer capacity.
  Evidence: `{"events_dropped":11,"overflow_events":0}`
- **MDS-F002 [UNVERIFIED]** Insufficient latency samples for sh-runtime::dispatch:LINK_CLIPS — only 1 sample(s); latency conclusions need at least 5 samples.
  Evidence: `{"samples":1}`
- **MDS-F003 [UNVERIFIED]** Insufficient latency samples for sh-runtime::dispatch:SET_FPS — only 1 sample(s); latency conclusions need at least 5 samples.
  Evidence: `{"samples":1}`
- **MDS-F004 [UNVERIFIED]** Insufficient latency samples for sh-runtime::dispatch:ADD_MEDIA_ASSET — only 2 sample(s); latency conclusions need at least 5 samples.
  Evidence: `{"samples":2}`
- **MDS-F005 [UNVERIFIED]** Insufficient latency samples for sh-runtime::dispatch:APPLY_EFFECT — only 2 sample(s); latency conclusions need at least 5 samples.
  Evidence: `{"samples":2}`
- **MDS-F006 [UNVERIFIED]** Insufficient latency samples for sh-runtime::dispatch:REMOVE_TRANSITION — only 3 sample(s); latency conclusions need at least 5 samples.
  Evidence: `{"samples":3}`
- **MDS-F007 [UNVERIFIED]** Insufficient latency samples for sh-runtime::dispatch:ADD_UPLOAD — only 2 sample(s); latency conclusions need at least 5 samples.
  Evidence: `{"samples":2}`
- **MDS-F008 [UNVERIFIED]** Insufficient latency samples for sh-runtime::dispatch:SET_CANVAS — only 1 sample(s); latency conclusions need at least 5 samples.
  Evidence: `{"samples":1}`
- **MDS-F009 [UNVERIFIED]** Insufficient latency samples for sh-runtime::dispatch:SET_FONTS — only 1 sample(s); latency conclusions need at least 5 samples.
  Evidence: `{"samples":1}`
- **MDS-F010 [UNVERIFIED]** Insufficient latency samples for sh-runtime::dispatch:UNLINK_CLIPS — only 1 sample(s); latency conclusions need at least 5 samples.
  Evidence: `{"samples":1}`
- **MDS-F011 [UNVERIFIED]** Insufficient latency samples for sh-runtime::dispatch:RESOLVE_OVERWRITE — only 2 sample(s); latency conclusions need at least 5 samples.
  Evidence: `{"samples":2}`
- **MDS-F012 [UNVERIFIED]** Insufficient latency samples for sh-runtime::dispatch:ADD_CLIP — only 4 sample(s); latency conclusions need at least 5 samples.
  Evidence: `{"samples":4}`
- **MDS-F013 [UNVERIFIED]** Insufficient latency samples for sh-runtime::dispatch:MOVE_CLIP — only 4 sample(s); latency conclusions need at least 5 samples.
  Evidence: `{"samples":4}`
- **MDS-F014 [UNVERIFIED]** Insufficient latency samples for sh-runtime::dispatch:ADD_TRACK — only 2 sample(s); latency conclusions need at least 5 samples.
  Evidence: `{"samples":2}`
- **MDS-F015 [RESOURCE_ANOMALY]** Memory pressure tier 'critical' observed — 14 resource sample(s) recorded pressure tier 'critical'.
  Evidence: `{"samples":14,"tier":"critical"}`

## 13. Measurement Limitations

- Coverage is limited to implemented measurement points (see `subsystem_registry.json`); a named subsystem is not a claim of complete coverage.
- Controlled instrumentation-overhead comparison (enabled vs disabled) was not performed in this session.
- Cross-process clock correlation precision is bounded by the IPC round-trip used to take the clock anchor.
- Statistical anomalies are never promoted to CONFIRMED DEFECT without direct recorded error or pixel evidence.
- No runtime performance improvement or long-duration (4-hour) qualification is claimed by this report.
