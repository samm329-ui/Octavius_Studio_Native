# Scheduling, resource costs and format boundaries

All bounds below are source verified for the named object. They are not application-wide memory limits or latency guarantees. Timing depends on the adapter, codecs, media, project and operating system.

## Scheduling and defensive loops

| Owner and trigger | Bound, termination and cancellation | Consequence and remaining risk |
|---|---|---|
| [Playback clock](../../apps/desktop/src-tauri/src/playback_clock.rs#L310) | Paused clock parks; playing clock measures elapsed monotonic time, publishes the desired key and sleeps to its tick cadence. Transport state writes are throttled to 100 ms. | Clock ticks do not imply rendered frames. Audio reconciliation uses valid device-clock samples; drift trim and reseek thresholds are 250 and 1000 ms. Audio transition ownership must be tested on the device. |
| [Live render worker](../../apps/desktop/src-tauri/src/preview_loop/render.rs#L213) | Wakes on target/configuration, parks when disabled or idle, samples the newest target and rejects superseded work. GPU admission is nonblocking. Snapshot rebuild and decoder operations have separate waits. | A blocking operation can delay observation of a newer target. Source-time acquisition and full render duration must be measured separately. No speculative prime is enabled. |
| [Snapshot rebuilder](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs) | Single build owner; 40 ms settle in the rebuild loop. Cold join uses 10 ms slices and a 3 s join budget. Existing same-project snapshots may be served while rebuilding. | Project epoch fences publication. Build budgets and cancellation checkpoints cannot interrupt every native call. A stale revision can be intentionally served during a rebuild. |
| [GStreamer reader](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1454) | Up to four windows per provider, subject to adaptive geometry limits. Appsink holds up to two buffers; window queue is nominally eight frames. For 16-bit, queue depth is reduced against 64 MiB, minimum one. Pull timeout 100 ms. | Reader queues apply backpressure and window epochs fence old segments. Pipeline state changes, driver calls and codec work may outlast the caller's desired response. Capacity exhaustion can defer a new cursor. |
| [GStreamer still acquisition](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2884) | Dedicated still window and memo, 5 s read timeout; loop checks cancellation and polls at 2 ms intervals. Memo byte budget 64 MiB. Window creation includes preroll and accurate flushing seek. | A timeout is not a hard interruption of a blocking GStreamer call. Initial nonzero seek must be qualified on the production path. Memo hits avoid some work; they do not establish cold latency. |
| [Still request scheduler](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs) | Queue capacity 8, render budget 30 s, decode timeout 5 s; join budget 3 s in 10 ms slices. Cancellation and epoch checks fence publication. | A caller can time out before a native call releases resources. Inspect cancellation-to-release and queue admission under rapid requests. |
| [GPU flights](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs) | At most three live permits, configurable down to one. Permit drop registers a queue completion callback; later admission polls the device and retires completed flights. Lost devices release their charge. | CPU submission return does not release the GPU charge. Callback polling and other users of the shared queue can affect admission. A deferred worker samples the newest target later. |
| [Live ring](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs) | Default 4 slots, maximum 8. Ready frames are drained/replaced in favor of the latest; consumed slots carry ownership until released. Publish records are bounded at 256. | Bounds cover slots, not all textures. Retained tap frames, GPU work and decoder windows hold additional references. |
| [Delivery worker](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs#L168) | Takes the latest ready frame, checks identity and applies [deadline policy](../../apps/desktop/src-tauri/src/monitor_presentation/deadline.rs). First usable frames may be late. Unmatched frames hold or drop; matched late frames use grace, audio drift and coverage. | Holding the previous image avoids a new black frame but may look frozen. Successful acceptance does not prove physical display. Project replacement is fenced at presentation. |
| [Surface presenter](../../rust/export/crates/gpu/src/surface.rs) | Acquires swapchain image, blits program texture, draws overlays, submits and calls present. Timeout skips; outdated reconfigures and retries; lost returns a typed error. FIFO present mode is selected. | FIFO may add queue wait. Surface recovery and device recovery are distinct. A successful present call is not desktop scanout evidence. |
| [Governor](../../apps/desktop/src-tauri/src/preview_loop/governor.rs) | Raster ladder 1, .75, .55, .4. Sensitive cost above 80% for 3 steps reduces scale; below 50% for 45 steps permits increasing it. | Fixed overhead and source-rate decode are excluded by the model. Scaling cannot solve a decode-only bottleneck. Actual rendered quality can change while transport size remains constant. |
| [Snapshot/cache service](../../apps/desktop/src-tauri/src/preview_render/service.rs) | Background segment work, cancellation and reader queues belong to the pre-render service. [Resolver](../../apps/desktop/src-tauri/src/preview_render/resolver.rs) controls cache selection. | Cache work competes for CPU, disk and memory. The live native ring is a different queue. Do not assume a cache hit without tracing the resolver and request mode. |
| [Audio session](../../rust/engine/crates/octavius-playback/src/audio_session.rs) | Preparation runs outside the device callback. [PCM ring](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs) supplies callback consumption; generation and ownership guard transitions. | Parking and silence can occur while destination audio is prepared. A full ring or zero sampled underruns does not prove audible continuity. |

## Cancellation and ownership boundaries

```mermaid
sequenceDiagram
 participant C as Clock or scrub request
 participant W as Render worker
 participant D as Decoder
 participant G as GPU queue
 participant P as Delivery
 C->>W: Publish latest key
 W->>D: Acquire source frame
 C->>W: Supersede generation or target
 D-->>W: Return or cancellation checkpoint
 W->>W: Recheck cancellation and identity
 alt still useful
   W->>G: Submit render work
   W->>P: Publish bounded frame
   P->>P: Recheck identity and deadline
 else obsolete
   W->>W: Release CPU ownership and permit
 end
 G-->>W: Completion callback after queue polling
```

Cancellation is cooperative. A seek already inside a native library may finish after supersession. A GPU submission cannot be recalled by dropping a CPU reference. Identity checks prevent publication of obsolete results at the checked boundaries, while permits and texture references govern lifetime. Lock ordering and contention require runtime traces to establish actual wait times. The diagram shows the intended successful fence sequence, including a cancellation checkpoint, and does not guarantee immediate interruption.

## Cost and memory map

| Stage | CPU, memory and GPU work | Measurement boundary |
|---|---|---|
| Resolve and snapshot | File lookup/probe, provider allocation, scene indexing and font state. Immutable snapshots can retain previous revisions. | Separate cold build, cache reuse, lock wait and stale snapshot service. |
| Decode | GStreamer demux, codec, conversion and optional D3D11 upload/convert/download. Reader copies packed samples into owned frame vectors. | Provider acquisition includes seek, preroll, queue wait and polling. Nested spans must not be added together. |
| Scene | Clip lookup, source-time mapping, keyframes, masks, transforms and effect parameter evaluation. CPU fallback can perform pixel composition. | Record evaluation separately from pixel work and provider blocking. |
| Upload and render | Upload packed pixels, acquire/reuse media textures, allocate intermediate targets, encode shader passes and submit to wgpu. Effects, transitions and overlapping tracks increase passes. | CPU upload/encode/submit durations are CPU observations. GPU timestamps and queue completion answer different questions. |
| Present | Sample program texture into acquired swapchain image, draw editor overlays and present. FIFO may wait on acquisition/composition. | Trace acquire, submit and present separately. Queue completion includes prior queue work and callback scheduling. Physical scanout requires desktop evidence. |
| Inspection | Tap retains program texture; pixel consumers can trigger copy/readback and row unpadding. Private stills and export can produce additional CPU buffers. | Count readbacks and retained references, including overlap with live work. |
| Audio | Decode/mix into PCM, ring writes, real-time callback reads, device scheduling. | Callback duration, occupancy, actual hardware time and audible output are separate signals. |

Illustrative packed payload sizes, excluding stride padding, allocator overhead and intermediates

| Resolution | RGBA8, one frame | RGBA16/FP16, one frame | Eight RGBA8 frames |
|---|---:|---:|---:|
| 1920 × 1080 | 7.91 MiB | 15.82 MiB | 63.28 MiB |
| 3840 × 2160 | 31.64 MiB | 63.28 MiB | 253.13 MiB |

These are arithmetic estimates, not observed allocations. Multiple provider windows, clips, active snapshots, swapchain images, scratch buffers and render targets can coexist. A 64 MiB 16-bit queue budget is per window and permits at least one frame. Row-padded readback can require more memory than a packed frame. GPU pool reuse and driver residency are not equivalent to live Rust object size.

## Format and colour support

| Area | Source-verified behavior | Qualification gap |
|---|---|---|
| CFR and VFR | Timeline frame keys use rational rates; source PTS is separate and selection uses time coverage. GStreamer segment/seek windows track epochs. | No current VFR, discontinuous PTS, B-frame or mixed-rate production accuracy test was run. DTS is a decoder concern and is not carried as the monitor frame identity. |
| Geometry | Source time applies trim, rate/remap and reverse. Decode geometry can be scaled; scene transforms and raster scaling run before presentation. | Verify rotation metadata, non-square pixels, aspect fit, odd dimensions and resampling quality on actual media. |
| Packed and planar | GStreamer converts negotiated decoder output to packed RGBA at the provider boundary. Planar YUV and chroma subsampling are upstream of the packed frame. | Codec/plugin negotiation, range and chroma siting require reference clips. Do not infer support for every RGB/BGRA/YUV variant from descriptor variants. |
| Precision | Canonical descriptors represent RGBA8, BGRA8, RGBA16, FP16 and float32. Standard GPU working texture is `Rgba8UnormSrgb`, straight alpha. Explicit FP16 linear-premultiplied graph/presentation paths exist. | Precision may be lost when converting to compatibility RGBA8. High-depth decoding and FP16 processing require separate end-to-end tests; representation support alone is insufficient. |
| Transfer and gamut | Compatibility bytes are sRGB encoded, Rec.709 primaries, full range. GPU sampling through an sRGB view decodes to linear. Some effect shaders explicitly use legacy byte-space math. | Verify primaries, transfer, matrix, limited/full range and alpha edge cases against reference images. HDR metadata does not prove HDR output or tone mapping. |
| Alpha | Standard GPU frames use straight alpha. Some masked intermediates are premultiplied. FP16 working representation is premultiplied linear. | Verify transparent edges, masks and compositing against export at fixed frames. |
| Display | [Canonical GPU boundary](../../rust/export/crates/gpu/src/canonical.rs) validates texture format and generation. [Surface](../../rust/export/crates/gpu/src/surface.rs) blits the program image and draws overlays separately. | Window compositor and physical monitor colour management, HDR mode and scanout remain unverified. |

## Power and efficiency

No current CPU package energy, GPU energy, utilization, clocks, thermals or physical display measurements were collected. The prior GPU sampler failed. CPU wall time cannot establish GPU execution or power. A future bounded run could correlate OS process counters and GPU adapter counters with existing stage spans, plus hardware energy counters where available. Report joules per displayed frame only if displayed frames and energy are independently measured. Avoid enabling expensive readback in the baseline run.
