# Unified live playback design

This is a proposed design for approval. The existing Rust session remains responsible for Octavius DSP, edit semantics and preparation. GStreamer supplies live media decode, bounded transport buffers and the output sink. Offline export remains unchanged.

```mermaid
flowchart LR
  UI[React controls] --> C[Octavius transport controller]
  C --> S[AudioSession preparation and native DSP]
  C --> V[Per-source GStreamer video providers]
  S --> D[Allowlisted GStreamer audio decode]
  D --> S
  S --> R[Bounded timestamped PCM]
  R --> A[GStreamer appsrc to audio sink]
  A --> K[Selected shared clock]
  K --> C
  C --> V
  V --> G[Octavius GPU renderer]
  G --> P[Native presenter]
  K --> P
```

The controller owns timeline position, loop policy, rate, generation and recovery. The sink supplies the preferred clock while valid. The native presenter schedules against the same clock mapping. Per-source decode pipelines are frame services, not autonomous timeline players. Where appropriate, assign the selected clock to GStreamer pipelines and explicitly map segment running time to the controller's timeline. An identical clock object alone does not align different base times.

## Lifecycle

1. Prepare source windows using the existing priority and cancellation rules. Select streams explicitly and record source timestamps.
2. Keep native DSP, automation and preroll. Feed timestamped PCM into a bounded output adapter. Respect backpressure outside streaming callbacks.
3. Preroll the output, obtain the selected clock and establish a timeline anchor. Publish readiness only for the current session generation.
4. On seek, increment generation, cancel obsolete work, flush queued output, rebuild required DSP state and establish a new segment/anchor. Re-arm only after readiness.
5. On device loss, park audio, publish degraded clock status and retry with bounded backoff. Reopen the selected/default device under explicit policy. Re-anchor without a time jump and reject old callbacks.
6. On pause or stop, stop scheduling, drain or flush according to transport intent and release resources on their owner threads. Do not run CPAL and GStreamer output concurrently.

## Illustrative Rust boundary

These types are a proposal. Adapt the real `AudioSession` API and existing identity types rather than introducing a competing controller.

```rust
#[derive(Clone, Copy, PartialEq, Eq)]
struct SessionToken { epoch: u64, generation: u64 }

struct TimelineAnchor {
    timeline_ns: u64,
    clock_ns: u64,
    rate: f64,
}

trait LiveAudioOutput {
    type Error;
    fn prepare(&mut self, token: SessionToken) -> Result<(), Self::Error>;
    fn start(&mut self, token: SessionToken, anchor: TimelineAnchor)
        -> Result<(), Self::Error>;
    fn flush(&mut self, token: SessionToken) -> Result<(), Self::Error>;
    fn stop(&mut self, token: SessionToken) -> Result<(), Self::Error>;
}
```

The implementation would own the GStreamer elements and bus on a control context. It must additionally expose readiness, clock observations, device state and errors tagged with the token. Use an asynchronous control channel for operations that can block. PCM packets need sample format, channel layout, timestamps and bounded capacity.

## Capability boundaries

Use a separate GStreamer-backed source reader for the existing preparation calls. Keep the existing window and source identity contracts. For playback rate and reverse clips, let Octavius map timeline time and preserve its DSP behavior. Qualify any GStreamer rate conversion against that behavior. Background jobs may use separate pipelines with their own job time domains and resource limits. They must not act as live playback clocks.

## Rollback

During qualification, select exactly one output implementation at session creation. The legacy path remains available only as an explicit development rollback until the replacement passes acceptance. It must not silently activate in a release that promises GStreamer-only live processing. Offline FFmpeg export retains its existing independent contracts.
