# Third GStreamer qualification

## Decision

Keep the legacy live reader as the production default. The GStreamer reader remains opt-in. Desktop equivalence, sustained recovery under memory pressure, and packaged dependency isolation have not passed.

CPAL, the effect rack, transport clock ownership and offline FFmpeg remain unchanged.

## Desktop comparison

The isolated Windows desktop runs used the same 60-second project, one local H.264 video and three independently generated AAC sources with mono, stereo and six-channel audio. The shell was a debug build with an older embedded frontend artifact. It predates the final allocation-recovery changes. The fixture uses FFmpeg for generation only. The launcher verifies a unique WebView2 profile before injecting the project.

The [extended UI-driven run](evidence/third-desktop-extended/summary.json) sampled 45 seconds per reader. Values below are observations from one run per reader, with diagnostics and module sampling enabled.

| Observation | Legacy | GStreamer |
| --- | ---: | ---: |
| First new preview publication after Play | 240 ms | 1,267 ms |
| Sampled peak process-tree private bytes | 1,364,176,896 | 1,285,955,584 |
| Device underrun frames reported | 0 | 0 |
| First nonzero software callback | 15.7 ms | 12.7 ms |
| Valid A/V drift samples | 42 | 44 |
| Maximum observed valid absolute drift | 14.1 ms | 13.3 ms |
| Ready windows at last sample | 26 | 26 |
| Sampled process-tree CPU time | 80.5 s | 79.9 s |
| Render underrun counter at last sample | 2 | 34 |
| Preview FPS at last sample | 29.6 | 30.3 |

Publication is a proxy, not a measured on-screen first frame. Software callback latency excludes hardware and acoustic latency. CPU time is the sum of observed process-counter increments over the sampled tree, including setup and probe overhead. Short-lived processes may be missed. The render underrun counter is cumulative and differs from device audio underrun frames. The playhead advanced from roughly 1–2 seconds to 45–47 seconds in the extended run. The earlier [15-second UI run](evidence/third-desktop-ui/) looped at the fixture's four-second marked out point and is superseded. The earlier [direct-command run](evidence/third-desktop-corrected/) also bypassed UI transport. One extended run per reader does not establish equivalence, especially with the slower GStreamer first publication.

## Graph diagnostics

Opt-in traces record graph creation, bus state changes, stream IDs, selected pads, and the preparation context where available. The [final focused decoder tests](evidence/third-decoder-final-tests.log) passed 10/10, including the four normally ignored fixture tests. No GLib graph warning was captured in those tests or the UI run. The earlier intermittent warning remains unexplained. Global GLib warnings include active candidate graphs because the GLib callback does not always identify a source graph.

## Memory pressure

The [initial pressure run](evidence/third-pressure/) was interrupted by Windows paging-file error 1455 during process sampling. The sampler now tolerates that error and writes case summaries incrementally.

The [subsequent run](evidence/third-pressure-fixed/pressure-summary.json) used Windows job memory limits with four clips cycling three independent compressed sources. At 64 and 96 MiB the child exited with 0xC0000409. The 64 MiB log reports a GLib thread-creation failure and the 96 MiB log reports an unhandled 960,000-byte allocation failure. At 160 and 256 MiB the 20-seek runs timed out after 45 seconds. These are debug harness results. Job assignment occurs immediately after launch and is not atomic with process creation.

The window slice copies and stereo downmix now use fallible allocations. Typed allocation failures return a window to Pending, with the existing worker backoff. A separate failure was traced to the resampler dropping the end of a 44.1 kHz live window. The live reader now drains the sinc tail, with a focused [length and impulse-position test](evidence/third-resample-test.log). Offline resampling retains its previous path.

The [resampled pressure run](evidence/third-pressure-resampled/pressure-summary.json) completed all 10 seeks at 160, 256 and 384 MiB. At 64 and 96 MiB the child still aborted with unhandled allocation failures. The exact allocation sites for those aborts are unconfirmed. The run demonstrates successful seeks within those larger fixed limits. Recovery after lifting a limit remains unverified. An additional typed error mapping for decoder PCM reservations was added after that run.

## Runtime isolation

The [staged release runtime static audit](evidence/staged-release-runtime-imports.json) inspected 43 DLLs reachable from conventional filenames for the reader allowlist. It found no forbidden imports or unresolved imports in that graph. The staged runtime also contains gstlibav, avcodec, avformat, avutil, avfilter, swresample and swscale libraries. The clean-package gate fails. The [legacy](evidence/third-desktop-extended/legacy-modules.json) and [GStreamer](evidence/third-desktop-extended/gstreamer-modules.json) desktop samples both observed gstlibav and FFmpeg DLLs in the shell. This does not identify the decoder selected for each audio stream. Sampling can miss short-lived modules, and the staged tree and debug shell do not constitute an installed-package audit.

## Remaining gates

Resolve the intermittent graph warning with a source-correlated trace. Repeat sustained desktop playback with valid audio and video clocks, actual output verification, long sessions, edits and seeks. Verify recovery after pressure is removed and isolate native decoder failures that can terminate the host. Audit the installed package and loaded modules for each supported codec path. Rebuild the current frontend and shell before final acceptance.

The desktop results predate the final resampling and allocation changes. The shell rebuild first failed under low system memory. Subsequent attempts were stopped when available system commit fell below 400 MiB, including a retry with reduced compiler parallelism. The final stress harness built successfully. The final desktop executable and current frontend artifact remain unqualified.
