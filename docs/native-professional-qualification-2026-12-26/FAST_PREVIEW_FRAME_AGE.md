# Fast preview can present a stale source frame

**Defective for exact requested-frame identity in the controlled probe.**
The fast path returns `Presented` for a valid live peek even when the
provider's source PTS is far behind the requested position. This is a live
freshness issue. The separate [memo finding](LIVE_FRAME_MEMO_IDENTITY.md)
shows how a late frame can also cross into blocking requests.

## Matched evidence

The [trace](preview-fast-composition-trace.log) uses the same 640×360
H.264 source, 30 fps and identity transform for generic and fast preview.
The generic CPU and GPU paths agreed byte for byte on all four frames.
The fast path used a separate production provider. A thin test wrapper
recorded the requested source time and the returned PTS while delegating
the peek unchanged.

| Requested | Returned PTS | Fast/generic RGBA mean absolute difference | Fast/FFmpeg reference |
| --- | --- | ---: | ---: |
| 0 ms | 0 ms | 0.000 | 1.499 |
| 1,000 ms | 266.667 ms | 7.697 | 8.646 |
| 2,000 ms | 533.333 ms | 8.726 | 9.687 |
| 3,000 ms | 800 ms | 8.899 | 9.846 |

Each request followed a prime and a 350 ms wait. This deliberately sparse
seek sequence differs from continuous playback. The test calls the production
fast renderer directly, without the desktop warmer or scheduler. It establishes
the path's response to late frames, with no claim about the frequency of the
condition in the desktop application. Physical presentation was unobserved.

## Boundary and correction

The GStreamer queue explicitly permits a late live fallback. In
`fast_path.rs::render_fast`, the returned frame passes payload and aspect
checks. Its PTS is recorded diagnostically and the bytes are returned as
`Presented`. The worker can then publish the frame under the requested
timeline key. The generic exact path and the fast live path have different
acquisition policies in this test.

Define the live freshness contract in source-frame intervals, including VFR,
retime and reverse playback. Carry actual source identity and PTS through
publication. When a peek is outside the allowed interval, hold the previous
complete presentation or request re-priming with a bounded policy. Verify
that stale results never enter exact caches. Avoid forcing a blocking decode
on the live worker.

The [probe](verify-mixed-device-workload.rs) is run with
`python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --preview-composition`.
Its assertions check execution and the generic GPU route. The fast-path
differences are reported for investigation.
