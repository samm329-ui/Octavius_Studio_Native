# 07 Current changes and evidence

## Comparison with the previous audit

The prior source audit used `7bfcc5b44ddff08bbb581ae7631ad2061f7e6862`. The current inspected HEAD is `d1a551a1063434d064548e0b35a6bbc1dde548d0`. This comparison uses the committed diff between those two revisions. It does not attribute authorship or establish runtime results.

| Area | Current implementation and effect |
|---|---|
| [Transport](../../apps/desktop/src-tauri/src/state/transport.rs) | Accepted seeks register audio ownership. Repeated held destinations compare in session frames to avoid repeated positioning and flushing. Explicit pause and stop clear live handoff prediction. |
| [Audio session](../../rust/engine/crates/octavius-playback/src/audio_session.rs) | Seek serials, revision fences, window readiness and bounded live handoff prediction coordinate prepared PCM. The prediction uses recent clock observations and preparation latency hints. Resume checks the actual position. Overlapping voices can share a pinned handoff target while it remains useful. |
| [Audio provider](../../rust/export/crates/decoder/src/audio_provider.rs) | Cancellable reads check pipe readiness, and incomplete positioned windows are rejected. Exclusive decoder leases prevent an older checkout from publishing over a newer owner. Retirement occurs outside the pool lock. These affect audio preparation, not video frame transport. |
| [Audio mixing](../../rust/export/crates/audio/src/lib.rs) | The current diff adds cancellable dry-clip preparation and associated checks. Audio preparation can abandon superseded work at supported boundaries. Export retains its non-cancellable entry point. |
| [GStreamer held frames](../../rust/export/crates/decoder/src/gstreamer_provider.rs) | Eligibility and cloning of a held frame occur under the same lock. Optional diagnostics count selection and reuse clones, copied bytes and timing buckets. This does not eliminate the pixel copy or the appsink copy. |
| [Audio trace](../../rust/engine/crates/octavius-playback/src/audio_trace.rs) | A bounded opt-in journal records generation, readiness, gate and callback handoff observations. Callback recording uses atomic fields and can drop events. A separate writer performs file I/O. |
| [Audio stage trace](../../rust/export/crates/decoder/src/audio_stage_trace.rs) | Worker-local preparation stages can record wall and available thread or child CPU times. Optional FFmpeg lifecycle markers reflect parent observation of CLI output. They can lag the actual operation. |
| Native surface and GPU | No changes in the compared range to the Preview surface, live worker, GPU executor or editor player directories. Existing native visibility, overlay and frame-fencing logic remains. |

## New audio diagnostic chain

```mermaid
sequenceDiagram
 participant T as Transport
 participant A as Audio session
 participant W as Preparation worker
 participant D as Decoder and mix
 participant C as Device callback
 participant J as Trace writer
 T->>A: Accept seek and sequence
 A->>W: Schedule current window
 W->>D: Cancellable preparation
 D-->>W: PCM or failure
 W-->>A: Publish if serial and revision match
 A->>A: Check live readiness
 C->>C: Consume eligible ring data or silence
 A-->>J: Bounded journal events
 C-->>J: Atomic event publication
```

The trace records handoff into the device callback. It cannot establish when speakers physically played the samples. Journal overflow or contention can drop observations. Check dropped counters before interpreting gaps. The callback does not acquire the seek-preparation control lock.

## Diagnostic controls

| Control | Scope |
|---|---|
| `OCTAVIUS_PREVIEW_DIAGNOSTICS=1` | [Production event trace](../../apps/desktop/src-tauri/src/preview_production_diag.rs), bounded queue and segmented JSONL in the temporary directory. CPU-observed timing spans include nested work. |
| `OCTAVIUS_HELD_FRAME_DIAG=1` | [Held-frame clone accounting](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L158), per-window statistics. Excludes other frame copies. |
| `OCTAVIUS_PREVIEW_CONVERT=software` | [GStreamer conversion selection](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1200). Changes the conversion path and therefore changes the workload. |
| `OCTAVIUS_PREVIEW_QUALIFY=1` | [Qualification trace](../../apps/desktop/src-tauri/src/preview_surface/qualification.rs), limited GPU readbacks and pixel summaries. Readback stalls the queue and can perturb timing. |
| `octavius-preview-ownership-trace.enable` in the temporary directory | [Window ownership trace](../../apps/desktop/src-tauri/src/preview_surface/ownership_trace.rs), process-specific JSONL. Marker is checked before trace initialization. |
| `OCTAVIUS_SEEK_DEVICE_TRACE=1` and `OCTAVIUS_SEEK_DEVICE_TRACE_PATH` | [Audio journal](../../rust/engine/crates/octavius-playback/src/audio_trace.rs), separate session files. Requires a writable path. |
| `OCTAVIUS_AUDIO_STAGE_TRACE=1` | [Audio preparation stages](../../rust/export/crates/decoder/src/audio_stage_trace.rs), enabled in preview preparation context. |
| `OCTAVIUS_FFMPEG_LIFECYCLE_TRACE=1` | [FFmpeg lifecycle markers](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L183), parent-observed log events where available. |

## Evidence limits

Source inspection establishes code paths and bounds. Existing tests establish intended coverage only until run. The earlier [qualification report](../preview-architecture-audit-20261229/qualification.md) describes a different executable and historical observations. No build, test, runtime trace, power measurement or direct desktop observation was performed for this atlas. Current physical display, actual audio continuity, latency distributions, GPU residency and export parity remain unverified.

## Reading a frame trace

1. Match project epoch, generation, revision and timeline frame index at admission and delivery.
2. Match each source cursor and requested source time to its decoder PTS and window epoch.
3. Check whether a miss caused a held texture, a discarded complete frame or a native skip.
4. Separate CPU wall spans from GPU timestamp queries and queue completion.
5. Check native visibility and occlusion, then obtain direct visible evidence for the same frame.
6. For audio, correlate seek serial, prepared window, callback gate and device clock. Obtain audible observations independently.
