# Native runtime ownership

The graph below describes source-level ownership and startup routes. It is not
a captured process tree or a count of simultaneously running workers.

```mermaid
flowchart TD
  Shell["Tauri desktop process"] --> UI["WebView2 frontend and its runtime processes"]
  Shell --> Store["Rust project store and app state"]
  Shell --> Supervisor["Worker supervisor"]
  Supervisor --> Clock["Playback clock"]
  Supervisor --> Preview["Render, snapshot, decode warmer, delivery workers"]
  Shell --> Scheduler["Render scheduler and still acquisition executor"]
  Shell --> Cache["Preview render cache service, if bound"]
  Shell --> Governor["Process-lifetime resource governor"]
  Shell --> Runtime["Native media runtime and in-process GStreamer"]
  Runtime --> FFmpeg["FFmpeg and ffprobe child processes when selected"]
  Shell --> Browser["Optional browser host and Chromium processes"]
```

## Ownership and lifetime

| Owner | Startup and shutdown evidence | Qualification |
| --- | --- | --- |
| Playback and preview | `app.rs:641-675` starts the clock and render loop. `preview_loop.rs:36-41` starts render, snapshot, decode warmer and delivery workers. Their sites register with the supervisor. | Confirmed source ownership. Measure wakeups, cancellation and publication latency under mixed load. |
| On-demand render scheduler | `state/core.rs:590-595` constructs the scheduler. Defaults in `state/render_scheduler.rs:17-18` allow one active render and eight pending. | Separate queue from the live loop. Verify actual caller mix and pressure before changing limits. Shutdown is called from `app.rs:803`. |
| Still acquisition | `state/still_acquisition.rs:130-146` starts its named worker with a bounded request owner. | Shutdown is called from `app.rs:800`. Verify cancellation during slow decode and live underrun. |
| Preview cache | `app.rs:641-654` binds the service when a cache root is available. `preview_render/service.rs:295-304` starts bake and reader workers. | Disabled serving clears the table but retains reusable artifacts. Shutdown at `service.rs:578-602` wakes and joins workers with a deadline. Measure idle and concurrent bake cost. |
| Resource governor | `app.rs:626` starts the governor unconditionally. `resource_governor.rs:75-90,158-169` creates a process-lifetime thread. | The spawn handle is not retained at the call site. Confirm shutdown and resource lifetime with a process trace. Telemetry sampler is separately opt-in at `app.rs:631-635`. |
| Browser | `browser/host/facade.rs:98` exposes ensure; startup explicitly leaves Chromium to the browser host. | Include browser child processes only when the feature is used. Capture the actual process tree and browser workload. |
| Exit | `app.rs:762-830` closes admission, stops playback and owned pools, and waits on the supervisor. | Timed-out survivors are reported. Verify exit during export, playback, browser work and blocked decode. No live shutdown capture was made. |

The [worker and subprocess inventory](runtime-owner-sites.jsonl) and
[summary](runtime-owner-summary.json) identify 91 thread constructors, 10
supervised-thread calls, 15 async task calls, 28 blocking-worker calls and
94 process constructors in the scanned source. Regenerate with
`python docs/native-professional-qualification-2026-12-26/audit-runtime-owners.py`.
The scan includes optional and inline test code and may match comments. It
excludes test directories and named test files. These counts are source sites,
not process counts. Resolve aliases, feature gates and actual callers before
assigning cost. The [dependency graph](DEPENDENCY_GRAPH.md) identifies declared
package relationships.
