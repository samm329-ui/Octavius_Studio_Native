# Diagnostic leftovers

**Confirmed** The current source contains unconditional console output in apps/editor-ui/src/store/upload-store.ts:380, 408, 677, 818-820 and 1152-1189, and panels/project-panel.tsx:827. The audio-split debug object includes native paths and source URLs. The project-panel log includes a file name and URL prefix. This can expose local media identifiers in developer console captures.

**Partial** The effect on UI latency and the production console configuration remain unmeasured. Some logs are on import and placement rather than the per-frame path. The native rendering diagnostics also have explicit environment gates, including OCTAVIUS_STAGE_READBACK in gpu/src/executor/core.rs:213.

**Recommendation** Inventory the diagnostic owners and retain actionable warnings. Gate verbose source data behind an explicit diagnostic setting, redact paths and URLs in exported logs, and measure overhead with the same workload before claiming a performance gain. Review support workflows before removing any diagnostic caller.

## Browser initialization

**Confirmed** `render/diagnostics.ts:30` defaults to BASIC in both browser and non-browser contexts. The `window` branch at line 822 schedules initialization on import. Lines 812-816 initialize the long-task observer, memory interval and RAF monitoring without checking OFF. The memory callback at line 752 and RAF logging callback in `raf-monitor.ts:174` return below VERBOSE, but their intervals are still created. The long-task observer at line 653 aggregates entries without a level guard and may log through `flushLongTaskWindow`. `native-preview-surface.tsx:66` imports the module.

**Partial** The source establishes initialization and callback work, including when OFF is selected. It does not establish the cost on WebView2, how often long tasks occur, or whether other app settings change the level. The Node harness banner comes from explicit initialization by a consumer, because automatic initialization itself requires `window`.

**Recommendation** Separate release telemetry from opt-in forensic monitoring. If OFF is intended to suppress observation, guard observer and timer lifecycle and provide teardown on level changes. Measure equivalent playback with and without instrumentation before attributing dropped frames to it.
