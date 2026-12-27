# Audit requirement review

The [mounted timeline trace](TIMELINE_DRAG_TRANSITION_FINDING.md) covers
snapping, cancellation, commit, scene evaluation, history and ruler seeking.
The [marker trace](TIMELINE_MARKER_DRAG_FINDING.md) covers creation, rapid
and delayed drags, editing, deletion and undo. The
[trim trace](TIMELINE_TRIM_WINDOW_EVIDENCE.md) records the limits of the
unequal-window fixture.

This review checks the deliverable against the original pasted objective and
the later stage-verification and footage requirements. Evidence of a defect can
complete an investigation of that defect. It does not qualify the product or
establish coverage of untested workflows.

## Six passes

| Requested pass | Evidence delivered | Remaining work |
| --- | --- | --- |
| Repository and architecture reality | [Baseline and verdict](README.md), [dependency graph](DEPENDENCY_GRAPH.md), [runtime ownership](RUNTIME_OWNERSHIP.md), [source build](CURRENT_SOURCE_BUILD.md) | Live process ownership and packaged startup/shutdown require execution evidence. |
| End-to-end data and control flow | [Workflow traces](WORKFLOW_TRACES.md), [panel checklist](PANEL_QUALIFICATION.md), [symbol traces](CONTROL_SYMBOL_TRACES.md), [IPC review](IPC_AND_RECONCILIATION.md) | Dynamic callbacks, enabled controls and all receipt-to-preview-to-reopen paths remain incomplete. |
| Mathematical and algorithmic correctness | [Time grids](TIME_GRID_EVIDENCE.md), [time remap](TIME_REMAP_FINDING.md), [keyed split](KEYED_SPLIT_FINDING.md), [waveform mapping](WAVEFORM_RETIME_MAPPING.md), [render contracts](RENDER_AND_COLOR_CONTRACTS.md) | Broader frame/sample parity, coordinate transforms and mixed-format rendering remain unverified. |
| Performance and resource forensics | [Performance evidence](PERFORMANCE_EVIDENCE.md), [overlap measurements](RESOURCE_OVERLAP_MEASUREMENTS.md#preview-under-contention), [admission callers](RESOURCE_ADMISSION_CALLERS.md), [runtime owners](RUNTIME_OWNERSHIP.md) | Headless preview, export, waveform and silent device overlap was measured. Sustained desktop presentation, per-process GPU residency and physical device timing remain unverified. |
| Industry comparison | [Capability comparison](README.md#5-workflow-and-panel-qualification) and linked official references, [footage matrix](FOOTAGE_PRECISION_QUALIFICATION.md#qualification-matrix) | Observable workflow comparison is documented. No measured competitor benchmark or proprietary implementation claim is established. |
| Root cause and remediation specification | [Ranked findings](README.md#6-ranked-findings-and-decisions), [sequenced corrections](SEQUENCE.md), [stage register](stage-register.json), [toolbar split](TOOLBAR_SPLIT_ID_FINDING.md), [save switch](SAVE_SWITCH_OWNERSHIP.md) and [export queue](EXPORT_QUEUE_OWNERSHIP.md) | Corrections are specified for demonstrated failures. The save test controls the path-lock interleaving and the queue test controls IPC replies. Unobserved boundaries need evidence before a root cause can be assigned. |

## Cross-cutting requirements

The [streaming delivery probe](DEPTH_DELIVERY_FINDING.md) establishes the
RGBA8 bottleneck for tested high-depth exports and the range-setting loss.
The [matched edit probe](EDIT_FORMAT_PARITY.md) covers static and moving 8/10/12/16-bit
transforms, effects, keyframes, retiming and mixed-depth dissolves.

| Requirement | Evidence and disposition |
| --- | --- |
| All 17 domains | [Domain register](DOMAIN_QUALIFICATION.md) names owners, findings and remaining checks for each domain. Several remain partial. |
| Every visible panel and editing control | [Panel register](PANEL_QUALIFICATION.md), [control evidence register](CONTROL_EVIDENCE_REGISTER.md), [symbol traces](CONTROL_SYMBOL_TRACES.md) and [mounted transition controls](PANEL_RUNTIME_EVIDENCE.md) cover 2,164 indexed JSX attributes and selected callback routes. [Tauri mock IPC](TAURI_IPC_EVIDENCE.md) adds fenced edits and event checks with runtime adaptations. [Keyframe controls](KEYFRAME_PANEL_EVIDENCE.md), [adjustment reload](ADJUSTMENT_RELOAD_FINDING.md), [source range and overwrite](EQUAL_COUNT_BATCH_FINDING.md), [Audio Lab Apply](AUDIO_LAB_REPOINT_FINDING.md), and [export controls](EXPORT_CONTROL_FINDING.md) add targeted interaction evidence. Real WebView IPC, visibility, dynamic paths, keyboard arbitration, presentation and persistence remain incomplete across the full application. |
| Stage-by-stage equivalent outputs | [Mandatory rule](STAGE_OUTPUT_VERIFICATION.md) and [validated register](stage-register.json) record comparable fixtures and explicit unknown boundaries. Coverage is fixture-specific. |
| Resolution, codecs and precision | [Footage qualification](FOOTAGE_PRECISION_QUALIFICATION.md) includes tested source layouts, codec profiles, alpha, tagged HDR, mixed-timeline export and full-range RGBA16-to-FP16 quantization. The mixed test demonstrates an FP16 failure on RGB16 stills. Camera RAW, full HDR delivery, editing parity for all formats and physical monitoring remain unqualified. |
| Source format metadata | [Native import trace](IMPORT_FORMAT_METADATA.md) demonstrates missing profile, layout and color tags in the persisted asset probe. Reopen and relink need a versioned source metadata contract. |
| Framework, algorithm, math, GPU/CPU, IPC, concurrency, memory, integration and legacy failure categories | [Architecture and ranked findings](README.md#6-ranked-findings-and-decisions), [render contracts](RENDER_AND_COLOR_CONTRACTS.md), [admission callers](RESOURCE_ADMISSION_CALLERS.md) and [runtime ownership](RUNTIME_OWNERSHIP.md) distinguish demonstrated faults from risks. Runtime costs remain incomplete. |
| Evidence classifications | [Baseline](README.md#baseline-and-method) defines Confirmed, Partial, Defective, Unverified and Recommendation. Apply them to each specific claim and capture. |
| Preserve working tree and protected text | [Baseline hashes](modified-file-hashes.json) cover the 46 originally modified files. Audit changes are confined to the new report directory. Untracked pre-existing work was retained. |
| Incremental corrections and no implementation | [Sequence](SEQUENCE.md) specifies owners, dependencies and acceptance gates. No application fixes, framework replacements or caption changes were made. |
| Native desktop target | [Architecture verdict](README.md#1-architecture-and-ownership) and [development build](CURRENT_SOURCE_BUILD.md) use the native desktop graph. Packaged release and hardware qualification remain open. |
| Evidence-based performance and fallback decisions | [Performance evidence](PERFORMANCE_EVIDENCE.md) records conditions and limits. [Render contracts](RENDER_AND_COLOR_CONTRACTS.md) identify explicit CPU routes and missing hardware evidence. |
| Reuse prior results and retain legacy until traced | [Run evidence](RUN_EVIDENCE.md) distinguishes historical artifacts, current-source tests and controlled harnesses. [Runtime ownership](RUNTIME_OWNERSHIP.md) and [sequence](SEQUENCE.md) retain unproven callers. |

The [destination probe](EXPORT_DESTINATION_SAFETY.md) covers cancellation,
artifact lookup and sequence cleanup. The [alpha probe](ALPHA_COMPOSITION_FINDING.md)
compares PNG and ProRes 4444 composition and transparent delivery. The
[industry reference check](INDUSTRY_REFERENCE_CHECK.md) records the public
documentation used for the capability comparison.

The architecture verdict and ranked findings have supporting evidence. Full
system qualification remains open. Prioritize the enabled-control receipt and
reopen matrix, matched mixed-format preview/export captures, and sustained
hardware measurements. Use the [sequence](SEQUENCE.md) for dependencies and
acceptance gates.
