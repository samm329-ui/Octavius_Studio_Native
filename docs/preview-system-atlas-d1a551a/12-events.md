# 12 Event and lifecycle reference

## 36 Event matrix

| Event | Code-level sequence | Ownership or failure boundary |
|---|---|---|
| Open project | Store replacement → project epoch → snapshot rebuild → provider slots → first frame | Old project work cannot publish into the new epoch. |
| Import media | Probe and project asset registration → resolve source → create or reuse provider | Missing or out-of-project source fails resolution. |
| Initial frame | Surface attach and bounds → snapshot → source acquisition → render → native present | Child visibility waits for a successful presentation. |
| Play | Transport readiness → preroll and audio arm → clock ticks → latest target | Audio may remain parked while destination PCM is prepared. |
| Playback | Clock → worker → nonblocking source peek → GPU → ring → delivery | Late or incomplete frames may be held or dropped. |
| Pause | Transport pause → audio prediction stop → audio pause → paused still refresh | An already submitted GPU frame can finish later. |
| Step | Transport step on frame grid → seek → still acquisition | Requested frame is fenced by still ownership. |
| Scrub | UI request coalescing → seek or still command → source time → native present | Old requests can be cancelled at checkpoints. |
| Rapid scrub | New request replaces target → previous work observes cancellation | Blocking decoder calls may finish before cancellation. |
| Clip switch | Active interval changes → different cursor and source time | Missing first frame can hold prior image or produce an internal placeholder. |
| Trim or split | Project revision changes → snapshot rebuild → new clip mapping | The Preview consumes revised state. Editing operations belong to the editor. |
| Retime | Time remap or rate changes → source-time evaluation → new source request | Source PTS need not equal timeline time. |
| Effect change | Revision invalidation → scene evaluation → effect passes | Old revision may be served during same-project rebuild, subject to fences. |
| Resize or zoom | UI geometry → native bounds → swapchain resize and raster policy | Window size and render raster can differ. |
| Fullscreen or menu | UI layout and occlusion update → native region → visibility reconciliation | Native child regions and WebView overlays have separate ownership. |
| Project replacement during work | Advance epoch → cancel or reject old work → build new snapshot | Final present checks ownership under the store gate. |
| Decoder failure | Provider reports miss or failure → held or blank internal texture → worker coverage check | No alternative Program Monitor pixel transport is activated. |
| GPU or surface loss | Device generation or surface error → recovery logic → new compatible presenter | Old-device textures are rejected. Physical recovery needs observation. |
| Minimize or restore | Visibility intent and bounds → child visibility reconciliation | A previous present does not prove current visibility. |
| Scope or eyedropper | Accepted program tap → requested pixel readback | Readback is lazy and can stall; guides are excluded. |
| Export inspection | Private still epoch and render context → CPU output | Does not present to the Program Monitor. |
| Shutdown | Cancel workers → release references → drop presenter → destroy HWND | Native resource retirement can outlast cancellation. |

## 37 Event ownership across threads

```mermaid
sequenceDiagram
 participant U as UI thread
 participant I as Tauri command
 participant C as Clock
 participant R as Render worker
 participant D as Delivery worker
 participant W as Win32 UI thread
 U->>I: Seek
 I->>C: Update transport state
 C->>R: Publish newest key
 R->>R: Acquire source and render
 R->>D: Publish ring descriptor
 D->>D: Validate identity
 D->>D: Present native texture
 D->>W: Reconcile visibility if needed
 W-->>U: Surface status event
```

This is a logical sequence for live delivery. The threads can overlap and a paused still uses its own scheduler. The UI event reports native state and does not carry program pixels. See [clock](../../apps/desktop/src-tauri/src/playback_clock.rs), [delivery](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs) and [surface](../../apps/desktop/src-tauri/src/preview_surface/mod.rs).
