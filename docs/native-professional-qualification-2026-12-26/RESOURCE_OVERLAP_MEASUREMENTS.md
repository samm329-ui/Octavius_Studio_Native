# In-process export overlap measurements

The [host device inventory](HOST_DEVICE_INVENTORY.md) records the devices
reported by Windows. The measurements below do not establish physical
playback or the active presentation adapter.

**Partial** Two independent native export jobs ran sequentially and concurrently in one process. Each job rendered 120 frames at 640×360, 30 fps from the same H.264 source. The [probe](verify-resource-overlap.rs) uses the native runtime directly. It bypasses desktop job admission, preview, audio and masks.

| Run | Job wall time | Peak tree RSS | Peak tree private | Sampled CPU | Peak process count |
| --- | --- | --- | --- | --- | --- |
| Sequential 1 | 6.545 s | 259.8 MiB | 241.0 MiB | 3.64 s | 3 |
| Concurrent 1 | 3.144 s | 264.8 MiB | 286.1 MiB | 4.45 s | 5 |
| Concurrent 2 | 3.294 s | 265.9 MiB | 283.3 MiB | 4.50 s | 5 |
| Sequential 2 | 4.916 s | 219.1 MiB | 223.9 MiB | 3.58 s | 3 |

The [recorded run](resource-overlap.log) reports 240 GPU frames and 221,184,000 readback bytes per pair in every run. All eight decoded output hashes matched. The [runner](run-resource-overlap.ps1) uses 200 ms process-tree sampling and a separate approximately one-second `nvidia-smi` poll. GPU global readings peaked at 24–25 MiB and 1–6% utilization. These readings do not establish per-process GPU residency under WDDM. Short-lived child CPU and memory peaks can be missed, summed RSS can double-count shared pages, and private bytes differ from resident memory.

The first sequential run was cold relative to later runs. The four runs show variability and overlap costs on this host, including greater sampled private memory and process count during concurrent work. They do not establish a general throughput improvement or an admission budget. The sampler and profiling were enabled for every run. A prior attempt stopped under the host-memory guard after two runs. The successful run limited fixture generation and independent decode threads.

For release qualification, repeat with the desktop process tree, real preview and audio, waveform and mask work, 4K and representative source codecs. Capture actual GPU residency with a suitable Windows GPU trace, per-stage latency distributions, pressure and cancellation. Attribute costs to the relevant owners before adjusting limits.

## Export alongside waveform analysis

The [mixed run](resource-mixed-overlap.log) compares one export with the same export plus repeated native per-channel analysis of a 60-second stereo WAV. The worker starts before export and stops cooperatively afterward. Run the same runner with `-Mixed` to reproduce it.

| Run | Job wall time | Peak tree private | Sampled CPU | Waveform passes |
| --- | ---: | ---: | ---: | ---: |
| Single 1 | 4.577 s | 180.7 MiB | 3.25 s | — |
| Mixed 1 | 3.003 s | 165.2 MiB | 5.92 s | 6 |
| Mixed 2 | 3.073 s | 173.5 MiB | 5.69 s | 7 |
| Single 2 | 2.968 s | 159.7 MiB | 2.02 s | — |

All four decoded video hashes matched. Each export used 120 GPU frames and reported 110,592,000 readback bytes. The first single run includes cold startup, so the ordering cannot establish a speedup. These are sampled host costs for one small workload. Desktop preview deadlines, audio device continuity, mask inference and OAMR reservation behavior remain unmeasured.

## Native device, export and waveform overlap

The [sampled run](mixed-device-samples.log) uses the current shell dependency
graph in a disposable test build. A real default WASAPI output plays a silent
60-second stereo source. The mixed run also repeatedly exports a 640×360
four-second video and analyzes a separate 60-second stereo WAV in the same
native process. No microphone is opened and system volume is unchanged.

| Measurement | Device alone | Mixed |
| --- | --- | --- |
| Sampled peak process-tree private memory | 31.6 MiB | 619.8 MiB |
| Sampled process-tree CPU time | 1.89 s | 27.14 s |
| Peak process count | 1 | 3 |
| Device callbacks at last sample | 1,398 | 1,411 |
| Reported underruns at last sample | 0 | 0 |
| Playhead at approximately 15 s wall | 13,992 ms | 14,122 ms |

The mixed run completed eight exports and 34 waveform passes. Its runtime
counters reported 960 GPU frames and 884,736,000 readback bytes. All eight
decoded video hashes matched. The output task finished after the 15-second
sampling window. GPU readings are global and cannot attribute VRAM to the
process. Process-tree samples can miss short peaks. The silent device clock
includes startup delay and does not prove physical latency or A/V sync.

This run does not include Program Monitor rendering, mask inference, desktop
presentation or OAMR admission. It is one comparison on one host, not a
release budget or speedup claim. Run `./docs/native-professional-qualification-2026-12-26/run-mixed-device-workload.ps1`
from the repository root. The shadow build adds only a test dependency and
test module; the application source is unchanged.

## Preview under contention

Three additional comparisons use the same silent device and 15-second sampling
window, with a headless loop calling the production generic preview renderer.
The mixed case also runs repeated GPU exports and waveform analysis. The
loop schedules its own 30 fps ticks and counts skipped deadlines. It does not
run the desktop worker, fast path, governor, warm queue or presentation surface.
Each comparison is one run per condition in a debug test build.

| Context and geometry | Alone p50 / p95 / p99 | Mixed p50 / p95 / p99 | Skipped ticks alone / mixed |
| --- | --- | --- | --- |
| CPU, default portrait canvas to 640×360 | 28.195 / 277.041 / 1006.909 ms | 35.730 / 450.963 / 1262.755 ms | 228 / 332 |
| CPU, matched 640×360 canvas | 3.943 / 27.153 / 191.633 ms | 5.441 / 38.998 / 394.320 ms | 96 / 132 |
| Live GPU policy, matched 640×360 canvas | 6.484 / 7.784 / 8.502 ms | 6.698 / 9.005 / 41.849 ms | 59 / 30 |

Evidence resides in [stage timing](mixed-preview-stage-timing.log),
[matched CPU](mixed-preview-matched.log) and [live policy](mixed-preview-live.log).
The first two runs use `PreviewRenderContext::new()`, which disables GPU
rendering. The default sequence canvas is 1080×1920 in the first run.
The matched run changes the sequence canvas to the source and output size.
The live-policy run uses `new_live_preview_shared`, nonblocking acquisition
and readback enabled. Its slow-frame records report the GPU backend, including
the first frame. The first render took 1,996 ms alone and 838 ms mixed;
initialization and other work outside the individually reported stages account
for part of that wall time. Do not interpret the percentile differences as a
controlled GPU speedup. Backend, decode policy and run conditions differ.

The live-policy run sampled 164.7 MiB peak private memory alone and 819.9 MiB
mixed, with 6.11 and 34.34 seconds of sampled process-tree CPU time. The mixed
case completed ten exports and 29 waveform passes. All ten decoded export hashes
matched. Both device runs reported zero underruns at the last sample. The
mixed slow-frame records show decode times of 35–40 ms in several frames,
alongside composite and readback times. This identifies measured expensive
stages, not the underlying reason for the decode delays.

The preview probe checks buffer size and source availability, and records stage
timing. It does not establish requested-versus-decoded frame identity, pixel
equivalence, physical A/V synchronization or what reached the monitor.
Nonblocking acquisition can serve a held frame. Qualify those boundaries with
correlated source frame IDs and presentation captures before accepting live
output. Reproduce with `-Preview`, `-MatchedPreview` or `-LivePreview` on
the [runner](run-mixed-device-workload.ps1).
