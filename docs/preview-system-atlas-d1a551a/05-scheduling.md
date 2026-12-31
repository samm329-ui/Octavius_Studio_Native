# 05 Scheduling and ownership

## 22. Latest target and frame ring

```mermaid
flowchart LR
 C[Clock or seek] --> K[Latest desired key]
 K --> W[Render worker]
 W -->|permit available| R[Render]
 W -->|budget full| K
 R --> F{Current generation and revision?}
 F -->|no| D[Discard]
 F -->|yes| Q[Bounded ready ring]
 Q -->|take latest| P[Delivery worker]
 P --> V{Identity and deadline acceptable?}
 V -->|yes| N[Native present]
 V -->|no| H[Hold or drop]
```

[Scheduler](../../apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs) carries the newest desired key. [Ring](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs) has four default slots, up to eight. Slot ownership and GPU permit lifetime differ. [GPU flight budget](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs) admits up to three live frames by default and retires work on queue completion. The worker re-samples the target after deferral.

The [deadline policy](../../apps/desktop/src-tauri/src/monitor_presentation/deadline.rs) uses frame age, identity, availability and audio drift. First or obsolete monitor states can accept a late usable frame. A held image may remain on screen while time advances. Generation, revision and project epoch are checked again at delivery.

## 23. Still request and supersession

```mermaid
sequenceDiagram
 participant U as Scrub controller
 participant C as Native command
 participant S as Still scheduler
 participant R as Still renderer
 participant P as Native presenter
 U->>C: Time, dimensions, request ID
 C->>S: Admit still with cancellation epoch
 S->>R: Evaluate snapshot and acquire frames
 U->>C: Newer request
 C->>S: Supersede prior request
 R-->>S: Result or cancellation
 S->>S: Check ownership again
 alt Current and valid
   S->>P: Present native texture
   P-->>C: Native result
 else Superseded
   S-->>C: Cancelled
 end
 C-->>U: Control response
```

[Still acquisition](../../apps/desktop/src-tauri/src/state/still_acquisition.rs) has a bounded queue and cooperative cancellation. A superseded native operation may finish before observing cancellation. Normal native stills return metadata after presentation. Private export inspection has separate ownership and may request CPU output.

## 24. Audio preparation and clock

```mermaid
flowchart TD
 T[Transport seek and sequence] --> A[Audio session seek ownership]
 A --> W[Preparation worker and window selection]
 W --> D[Audio decode and mix]
 D --> B[Prepared PCM windows]
 B --> G[Readiness gate]
 G -->|ready| R[Positioned PCM ring]
 G -->|not ready| P[Park and prepare]
 P --> W
 R --> C[Device callback]
 C --> O[Device output]
 C --> K[Clock observation]
 K --> T
```

[Transport](../../apps/desktop/src-tauri/src/state/transport.rs) registers accepted seek destinations. [Audio session](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3720) fences preparation with seek serial and clip revision. A duplicate held destination avoids an unnecessary repeat seek. The worker can choose a bounded predicted handoff for a moving transport. Actual readiness is checked against the live position. Pause and stop clear prediction.

The audio decoder uses its own [audio provider](../../rust/export/crates/decoder/src/audio_provider.rs) and [mixing code](../../rust/export/crates/audio/src/lib.rs). Device callback consumption and hardware playback are different observations. A full ring can contain audio for an earlier generation. [Device clock](../../rust/engine/crates/octavius-playback/src/device_clock.rs) is used only when valid and recent.

## 25. Audio seek handoff

```mermaid
sequenceDiagram
 participant T as Transport
 participant A as Audio session
 participant W as Preparation worker
 participant R as PCM ring
 participant C as Device callback
 T->>A: Accept seek and sequence
 A->>A: Advance seek ownership
 A->>R: Invalidate old queued audio
 A->>W: Prepare required windows
 C->>R: Consume only eligible generation
 W-->>A: Publish current prepared PCM
 T->>A: Recheck actual destination readiness
 alt Ready
   A->>R: Arm positioned output
   C->>R: Consume PCM
 else Unready
   A->>W: Continue preparation
   C-->>C: Park or output silence
 end
```

This is the logical ownership sequence. Some preparation is already complete and a duplicate seek can reuse ownership. Windowed clips, overlapping voices and moving handoff affect the preparation order. The prediction is a scheduling hint and does not authorize playing an unready window. See [handoff selection](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1027) and [readiness](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3352).

## 26. Native window visibility and occlusion

```mermaid
flowchart TD
 U[Editor panel bounds, clip and occlusions] --> B[Native bounds in physical pixels]
 B --> W[Win32 child window region]
 W --> V{Visibility predicate}
 P[Successful native present] --> V
 V -->|wanted, visible bounds, presented, presenting, no failure| S[Show child]
 V -->|otherwise| H[Hide child]
 S --> O[Windows composition]
 H --> O
```

[Native surface state](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L421) reconciles visibility. [Win32 host](../../apps/desktop/src-tauri/src/preview_surface/win32.rs#L153) scales and clips occlusions, uses region intersection and subtraction, and transfers region ownership to Windows after successful `SetWindowRgn`. Visibility changes run on the UI thread. The presenter is destroyed before its HWND. Fullscreen and menus change layout and occlusion inputs.

The child can be hidden when the latest native outcome is unsuccessful. Window visibility, swapchain success and physical output remain separate facts. The overlay geometry drawn into the swapchain is separate from WebView menus and dialogs.

## 27. Project replacement and shutdown

```mermaid
flowchart TD
 P[Replace project] --> E[Advance project epoch]
 E --> C[Cancel or invalidate work]
 C --> S[Build new snapshot]
 S --> F{Epoch still current?}
 F -->|yes| A[Admit new frames]
 F -->|no| D[Release obsolete snapshot]
 X[Shutdown] --> W[Wake and stop workers]
 W --> R[Release ring and provider references]
 R --> G[Drop presenter]
 G --> H[Destroy HWND]
```

Project epoch distinguishes reopening the same project. Revisions track edits within that project. Presentation checks the epoch while holding the store gate, so replacement cannot interleave with the final native call. GPU queue work and decoder resources can outlive a cancellation request until their owners retire them.

## PCM ring at the bit boundary

```mermaid
flowchart LR
 M[Mixed stereo f32] --> B[Convert samples to u32 bits]
 B --> S[Atomic sample slots]
 S --> P[Release write counter]
 P --> A[Consumer acquire counter]
 A --> F[Read bits as f32]
 F --> C[Release read counter]
 C --> D[Producer may reuse slots]
```

[PCM ring](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs) stores interleaved left and right samples as atomic 32-bit bit patterns. It also stores per-frame rate information. The producer publishes its write counter after writing samples. The consumer advances its read counter after consuming them. A flush moves the read counter to the write counter. Generation checks at the session boundary prevent old output from being consumed after a seek.

The session target is 48,000 stereo frames/s. The default 64 blocks of 128 frames hold 8,192 frames, about 170.7 ms at unit rate. The sample and rate arrays total 98,304 bytes at that capacity, excluding counters and other session allocations. The windowed preparation budget is separate from the ring. Device callback handoff time and estimated device playback time are distinct.
