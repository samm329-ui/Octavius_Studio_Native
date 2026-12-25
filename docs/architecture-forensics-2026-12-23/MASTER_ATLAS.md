# Octavius Studio — Master Atlas · One Index Diagram + Connected Detail Diagrams

```mermaid
flowchart TB
  classDef good fill:#dff3e8,stroke:#207a46,color:#0d3d22
  classDef ok fill:#eef2f7,stroke:#4a5568,color:#1a202c
  classDef warn fill:#fff4d6,stroke:#b7791f,color:#5f4200
  classDef bad fill:#ffe3e3,stroke:#c53030,color:#6b1111
  classDef crit fill:#ffd1d1,stroke:#9b1c1c,color:#4d0505,stroke-width:3px
  classDef measured fill:#e3ecff,stroke:#2b4c9b,color:#0f2557
  classDef gap fill:#f1e8ff,stroke:#6b46c1,color:#33205e
  classDef wip fill:#d9f2f2,stroke:#0f766e,color:#083344
  classDef detail fill:#fdf2f8,stroke:#9d174d,color:#500729

  D0["D0 · MASTER INDEX<br/>one node per region · each detail diagram repeats the same ID"]:::detail
  D0_RULE["LINKING RULE<br/>a node with the same ID in two diagrams<br/>is the SAME component"]:::ok
  D0_POS["Product position<br/>professional NLE for movies and episodic"]:::ok
  D0_UI["UI · Next.js + React + TypeScript"]
  D0_IPC["IPC · Tauri · 274 octavius commands"]
  D0_SHELL["SHELL · AppState + workers + clock"]
  D0_STATE["STATE · Rust Store authoritative<br/>TS store optimistic mirror"]
  D0_ENGINE["ENGINE · rust/engine 15 crates"]
  D0_EXPORT["EXPORT · rust/export 19 crates"]
  D0_STORAGE["STORAGE · project file · assets<br/>VCS objects · preview cache"]

  D1["D1 · UI CONTROL SURFACE · detail"]:::detail
  D2["D2 · PROJECT SCHEMAS · detail"]:::detail
  D3["D3 · STATE AND PERSISTENCE · detail"]:::detail
  D4["D4 · DECODE · detail"]:::detail
  D5["D5 · PLAYBACK AND DELIVERY · detail"]:::detail
  D6["D6 · RENDER AND GPU · detail"]:::detail
  D7["D7 · EXPORT AND MUX · detail"]:::detail
  D8["D8 · AUDIO · detail"]:::detail
  D9["D9 · TEXT AND CAPTIONS · detail"]:::detail
  D10["D10 · CACHES AND RESOURCES · detail"]:::detail
  D11["D11 · AI CLIPPING BROWSER · detail"]:::detail
  D12["D12 · BREAKPOINT REGISTER · detail"]:::detail

  D0 --> D0_POS
  D0 --> D0_UI
  D0 --> D0_IPC
  D0 --> D0_SHELL
  D0 --> D0_STATE
  D0 --> D0_ENGINE
  D0 --> D0_EXPORT
  D0 --> D0_STORAGE
  D0_UI --> D1
  D0_STATE --> D2
  D0_STATE --> D3
  D0_ENGINE --> D4
  D0_SHELL --> D5
  D0_EXPORT --> D6
  D0_EXPORT --> D7
  D0_ENGINE --> D8
  D0_ENGINE --> D9
  D0_SHELL --> D10
  D0_SHELL --> D11
  D0_EXPORT --> D12
  D0 --- D0_RULE
```

```mermaid
flowchart TB
  classDef ok fill:#eef2f7,stroke:#4a5568,color:#1a202c
  classDef warn fill:#fff4d6,stroke:#b7791f,color:#5f4200

  D1["D1 · UI CONTROL SURFACE"]:::ok
  subgraph MENUS["Menu bar · Premiere-style · all features shown, unavailable greyed out"]
    D1_MENU_FILE["File"]:::ok
    D1_MENU_EDIT["Edit"]:::ok
    D1_MENU_CLIP["Clip"]:::ok
    D1_MENU_SEQ["Sequence"]:::ok
    D1_MENU_MARK["Markers"]:::ok
    D1_MENU_GFX["Graphics and Titles"]:::ok
    D1_MENU_VIEW["View"]:::ok
    D1_MENU_WIN["Window"]:::ok
    D1_MENU_HELP["Help"]:::ok
  end
  subgraph TOOLS["Editing toolbox · 8 engine tools"]
    D1_T_SELECT["select · V"]:::ok
    D1_T_TRACK["trackSelect · A"]:::ok
    D1_T_RIPPLE["rippleEdit · B"]:::ok
    D1_T_RAZOR["razor · C"]:::ok
    D1_T_PEN["pen · P"]:::ok
    D1_T_RECT["rectangle · R"]:::ok
    D1_T_HAND["hand · H"]:::ok
    D1_T_TEXT["text · T"]:::ok
  end
  subgraph PANELS["Panels"]
    D1_P_PROJECT["Project / Media Panel"]:::ok
    D1_P_SOURCE["Source Monitor"]:::ok
    D1_P_PROGRAM["Program Monitor"]:::ok
    D1_P_TIMELINE["Timeline"]:::ok
    D1_P_FX["Effect Controls"]:::ok
    D1_P_TEXT["Text / Captions"]:::ok
    D1_P_KF["Keyframes"]:::ok
    D1_P_CURVES["Curves"]:::ok
    D1_P_AUDIO["Audio"]:::ok
    D1_P_EXPORT["Export"]:::ok
    D1_P_BROWSER["Browser agent workspace"]:::ok
  end
  subgraph DIALOGS["Dialogs"]
    D1_D_PREFS["Preferences"]:::ok
    D1_D_PROJ["Project Settings"]:::ok
    D1_D_SEQ["Sequence Settings"]:::ok
    D1_D_KEYS["Keyboard Shortcuts"]:::ok
  end
  subgraph CONTEXT["Context menus"]
    D1_C_CLIP["Clip"]:::ok
    D1_C_TIMELINE["Timeline"]:::ok
    D1_C_MASK["Mask"]:::ok
    D1_C_EFFECT["Effect"]:::ok
    D1_C_PROJECT["Project panel"]:::ok
    D1_C_MONITOR["Monitor view"]:::ok
  end
  D1_ROUTE["interaction routing<br/>handler → EditorCommand builder"]:::ok
  D1_DISPATCH["dispatch facade<br/>TS reducer + octavius_dispatch"]:::ok
  D0["D0 · MASTER INDEX"]:::ok

  D1 --> D1_MENU_FILE
  D1 --> D1_MENU_EDIT
  D1 --> D1_MENU_CLIP
  D1 --> D1_MENU_SEQ
  D1 --> D1_MENU_MARK
  D1 --> D1_MENU_GFX
  D1 --> D1_MENU_VIEW
  D1 --> D1_MENU_WIN
  D1 --> D1_MENU_HELP
  D1 --> D1_T_SELECT
  D1 --> D1_T_TRACK
  D1 --> D1_T_RIPPLE
  D1 --> D1_T_RAZOR
  D1 --> D1_T_PEN
  D1 --> D1_T_RECT
  D1 --> D1_T_HAND
  D1 --> D1_T_TEXT
  D1 --> D1_P_PROJECT
  D1 --> D1_P_SOURCE
  D1 --> D1_P_PROGRAM
  D1 --> D1_P_TIMELINE
  D1 --> D1_P_FX
  D1 --> D1_P_TEXT
  D1 --> D1_P_KF
  D1 --> D1_P_CURVES
  D1 --> D1_P_AUDIO
  D1 --> D1_P_EXPORT
  D1 --> D1_P_BROWSER
  D1 --> D1_D_PREFS
  D1 --> D1_D_PROJ
  D1 --> D1_D_SEQ
  D1 --> D1_D_KEYS
  D1 --> D1_C_CLIP
  D1 --> D1_C_TIMELINE
  D1 --> D1_C_MASK
  D1 --> D1_C_EFFECT
  D1 --> D1_C_PROJECT
  D1 --> D1_C_MONITOR
  D1_MENU_FILE --> D1_ROUTE
  D1_MENU_EDIT --> D1_ROUTE
  D1_MENU_CLIP --> D1_ROUTE
  D1_MENU_SEQ --> D1_ROUTE
  D1_MENU_MARK --> D1_ROUTE
  D1_MENU_GFX --> D1_ROUTE
  D1_MENU_VIEW --> D1_ROUTE
  D1_MENU_WIN --> D1_ROUTE
  D1_MENU_HELP --> D1_ROUTE
  D1_T_SELECT --> D1_ROUTE
  D1_T_TRACK --> D1_ROUTE
  D1_T_RIPPLE --> D1_ROUTE
  D1_T_RAZOR --> D1_ROUTE
  D1_T_PEN --> D1_ROUTE
  D1_T_RECT --> D1_ROUTE
  D1_T_HAND --> D1_ROUTE
  D1_T_TEXT --> D1_ROUTE
  D1_C_CLIP --> D1_ROUTE
  D1_C_TIMELINE --> D1_ROUTE
  D1_C_MASK --> D1_ROUTE
  D1_C_EFFECT --> D1_ROUTE
  D1_C_PROJECT --> D1_ROUTE
  D1_C_MONITOR --> D1_ROUTE
  D1_ROUTE --> D1_DISPATCH
  D1_DISPATCH --> D0
```

```mermaid
flowchart TB
  classDef ok fill:#eef2f7,stroke:#4a5568,color:#1a202c
  classDef warn fill:#fff4d6,stroke:#b7791f,color:#5f4200
  classDef good fill:#dff3e8,stroke:#207a46,color:#0d3d22

  D2["D2 · PROJECT SCHEMAS · octavius-core model.rs"]:::ok
  D2_PROJECT["Project<br/>id · name · version · rootSequenceId<br/>sequences · tracks · clips · assets<br/>effects · transitions · captions · keyframes<br/>markers · ui · uploads · folders · mediaAssets<br/>fonts · keyframesByClip · background<br/>viewTimeline · timelineMarkers · sourceMarkers<br/>globalGrading · masterVolume"]:::ok
  D2_SEQ["Sequence<br/>id · name · duration ms · fps<br/>canvas width height · trackIds<br/>background · timebase num den<br/>pixelAspect num den"]:::ok
  D2_TRACK["Track<br/>id · type · group · name · order<br/>locked · muted · hidden<br/>clipIds authoritative membership<br/>pairedTrackId V↔A<br/>format stereo mono adaptive 5.1<br/>solo · appliedEffects"]:::ok
  D2_CLIP["Clip<br/>id · type · trackId · assetId<br/>name · display from to · trim from to<br/>transform · details open record<br/>appliedEffects · effectIds · keyframeIds<br/>metadata · linkGroupId<br/>rotoscope subject source matte fields<br/>label · isMerged · mergedClipData<br/>sourceFps · sourceDuration<br/>insertionIn · insertionOut"]:::ok
  D2_MEDIA["MediaAsset<br/>id · name · kind · duration · width height fps<br/>probe · persistStatus · assetRef<br/>decodeStrategy · nativePath · sourceUrl<br/>provenance · storageMode<br/>contentHash SHA-256 · sizeBytes<br/>sourceReview · proxy"]:::ok
  D2_TRANS["Transition<br/>id · placement IN OUT BETWEEN<br/>alignment · easing · handles"]:::ok
  D2_UI["UiState · ActiveTool · selection<br/>playhead · zoom · scroll · marks"]:::ok
  D2_KEY["keyframesByClip<br/>HashMap clip id → untyped JSON"]:::ok
  D2_ENV["Project file envelope<br/>format · schema_version · generator · project"]:::good
  D2_DUP1["DUPLICATION<br/>uploads AND mediaAssets<br/>both persisted"]:::warn
  D2_DUP2["DUPLICATION<br/>flat duration width height fps<br/>AND the same values inside probe"]:::warn
  D0["D0 · MASTER INDEX"]:::ok

  D2 --> D2_PROJECT
  D2 --> D2_SEQ
  D2 --> D2_TRACK
  D2 --> D2_CLIP
  D2 --> D2_MEDIA
  D2 --> D2_TRANS
  D2 --> D2_UI
  D2 --> D2_KEY
  D2 --> D2_ENV
  D2_PROJECT --> D2_DUP1
  D2_MEDIA --> D2_DUP2
  D2 --> D0
```

```mermaid
flowchart TB
  classDef ok fill:#eef2f7,stroke:#4a5568,color:#1a202c
  classDef good fill:#dff3e8,stroke:#207a46,color:#0d3d22
  classDef warn fill:#fff4d6,stroke:#b7791f,color:#5f4200
  classDef bad fill:#ffe3e3,stroke:#c53030,color:#6b1111
  classDef crit fill:#ffd1d1,stroke:#9b1c1c,color:#4d0505,stroke-width:3px
  classDef measured fill:#e3ecff,stroke:#2b4c9b,color:#0f2557
  classDef gap fill:#f1e8ff,stroke:#6b46c1,color:#33205e
  classDef wip fill:#d9f2f2,stroke:#0f766e,color:#083344

  D3["D3 · STATE AND PERSISTENCE"]:::ok
  D3_TS["TS EngineStore<br/>optimistic mirror · snapshot + param diff history"]:::ok
  D3_RS["Rust Store · authoritative<br/>project + History + clipboard + revision"]:::good
  D3_CMD["EditorCommand union<br/>shared by TS and Rust"]:::ok
  D3_RED_TS["TS reducer"]:::ok
  D3_RED_RS["Rust reducer reduce.rs<br/>validate then mutate"]:::ok
  D3_DELTA["compact history path<br/>clip edits + param diffs"]:::good
  D3_SNAP["snapshot fallback<br/>whole Project JSON"]:::bad
  D3_BATCH["batch accumulator<br/>one undo per gesture"]:::ok
  D3_REV["revision + changed slices"]:::good
  D3_EVT["octavius://project-changed"]:::ok
  D3_SAVE["octavius_project_save<br/>capability token · spawn_blocking"]:::ok
  D3_SER2["second full serialization<br/>only to count bytes"]:::warn
  D3_FILE["project.octavius<br/>JSON envelope + migrations"]:::ok
  D3_LOAD["octavius_project_load<br/>publication gate fail closed"]:::good
  D3_REC["RecoverySession journal"]:::ok
  D3_AUTO["localStorage autosave<br/>acs_project_v1"]:::warn
  D3_VCS["octavius-vcs<br/>SHA-256 snapshots · DAG · merge · milestones<br/>VCS_ENABLED = false in the shell"]:::gap
  D3_CAND["candidate publication pipeline<br/>write_candidate · save_candidate_version<br/>no shell callers"]:::gap
  D3_HIST["BREAK · snapshot fallback cost<br/>MEASURED 56.389 ms vs 4.345 ms<br/>undo p50 79.745 ms vs 0.317 ms<br/>4-hour ops 96-152 ms · max 292.6 ms"]:::bad
  D3_DRIFT["BREAK · 1 ULP float drift<br/>on undo and redo"]:::crit
  D0["D0 · MASTER INDEX"]:::ok

  D3 --> D3_TS
  D3 --> D3_RS
  D3 --> D3_CMD
  D3_CMD --> D3_RED_TS
  D3_CMD --> D3_RED_RS
  D3_TS --> D3_RED_TS
  D3_RS --> D3_RED_RS
  D3_RS --> D3_DELTA
  D3_RS --> D3_SNAP
  D3_SNAP --> D3_HIST
  D3_SNAP --> D3_DRIFT
  D3_RS --> D3_BATCH
  D3_BATCH --> D3_SNAP
  D3_RS --> D3_REV
  D3_REV --> D3_EVT
  D3_EVT --> D3_TS
  D3_RS --> D3_SAVE
  D3_SAVE --> D3_SER2
  D3_SAVE --> D3_FILE
  D3_FILE --> D3_LOAD
  D3_LOAD --> D3_RS
  D3_FILE --> D3_REC
  D3_FILE --> D3_AUTO
  D3_RS --> D3_VCS
  D3_VCS --> D3_CAND
  D3 --> D0
```

```mermaid
flowchart TB
  classDef ok fill:#eef2f7,stroke:#4a5568,color:#1a202c
  classDef good fill:#dff3e8,stroke:#207a46,color:#0d3d22
  classDef warn fill:#fff4d6,stroke:#b7791f,color:#5f4200
  classDef bad fill:#ffe3e3,stroke:#c53030,color:#6b1111
  classDef crit fill:#ffd1d1,stroke:#9b1c1c,color:#4d0505,stroke-width:3px
  classDef measured fill:#e3ecff,stroke:#2b4c9b,color:#0f2557

  D4["D4 · DECODE"]:::ok
  D4_ASSET["content-addressed media<br/>project assets hash16.ext"]:::good
  D4_LIMIT["WindowLimiter<br/>admission enforced at spawn time<br/>typed CAPACITY_EXHAUSTED"]:::good
  D4_ADAPT["adaptive per-provider limit 1-4<br/>resolution · threads · bit depth · pressure"]:::good
  D4_GLOBAL["global ceiling<br/>Normal 16 · Elevated 8 · Critical 4<br/>same constant on every machine"]:::bad
  D4_FF["ffmpeg.exe child<br/>software decode"]:::ok
  D4_GST["GStreamer pipeline"]:::ok
  D4_THREADS["decoder threads + reader thread<br/>+ pixel conversion"]:::warn
  D4_PIPE["raw RGBA pipe"]:::warn
  D4_PREFETCH["prefetch 8 frames per window"]:::ok
  D4_HW["hardware decode surface<br/>downloaded back to CPU RGBA"]:::warn
  D4_SEEK["seek · window reposition<br/>drop-late loop"]:::ok
  D4_SEG["baked segment reader<br/>own ffmpeg child"]:::ok
  D4_MEAS["MEASURED<br/>p95 18.5 ms · 64 ms · 142 ms · 3577 ms<br/>at 1 · 4 · 8 · 12 streams<br/>seek p50 297 · 959 · 2484 · 2790 ms"]:::measured
  D4_HWMEAS["MEASURED · hardware decode 0.21x"]:::measured
  D0["D0 · MASTER INDEX"]:::ok

  D4 --> D4_ASSET
  D4_ASSET --> D4_FF
  D4_ASSET --> D4_GST
  D4_ASSET --> D4_SEG
  D4 --> D4_LIMIT
  D4_LIMIT --> D4_ADAPT
  D4_ADAPT --> D4_GLOBAL
  D4_LIMIT --> D4_FF
  D4_LIMIT --> D4_GST
  D4_FF --> D4_THREADS
  D4_THREADS --> D4_PIPE
  D4_FF --> D4_PREFETCH
  D4_HW --> D4_PIPE
  D4_PIPE --> D4_SEEK
  D4_GLOBAL --> D4_MEAS
  D4_THREADS --> D4_MEAS
  D4_HW --> D4_HWMEAS
  D4 --> D0
```

```mermaid
flowchart TB
  classDef ok fill:#eef2f7,stroke:#4a5568,color:#1a202c
  classDef good fill:#dff3e8,stroke:#207a46,color:#0d3d22
  classDef warn fill:#fff4d6,stroke:#b7791f,color:#5f4200
  classDef bad fill:#ffe3e3,stroke:#c53030,color:#6b1111
  classDef gap fill:#f1e8ff,stroke:#6b46c1,color:#33205e

  D5["D5 · PLAYBACK AND DELIVERY"]:::ok
  D5_UI["UI transport · play pause seek step"]
  D5_CMD["octavius_playback_* commands"]:::ok
  D5_GATE["transport gate<br>store stays the project writer"]:::good
  D5_ENGINE["PlaybackEngine anchor<br>playhead = anchor + elapsed × rate"]:::good
  D5_CLOCK["clock thread 8 ms"]:::ok
  D5_PREROLL["preroll · 500 ms cap"]:::ok
  D5_SCHED["FrameScheduler<br>AtomicU64 newest wins"]:::good
  D5_SNAP["SnapshotCache<br>generation + revision · stale-while-revalidate"]:::good
  D5_WORKER["render worker"]:::ok
  D5_RING["PreviewRing 4-8"]:::good
  D5_DELIVERY["delivery · identity check + deadline decide"]:::good
  D5_DROP["drop or hold keeps previous frame"]:::good
  D5_SURFACE["native surface present<br>GPU texture stays on GPU"]:::good
  D5_READBACK["canvas readback GPU to CPU"]:::bad
  D5_JS["Tauri channel → JS → WebGPU upload"]:::bad
  D5_STREAM["FrameStream 64/256 MiB"]:::good
  D5_ACK["ack / fetched"]:::ok
  D5_SEEK["seek · generation bump<br>cancel live token · fence sidecar"]:::good
  D5_SCAN["BREAK · full scan per live frame<br>collect_skipped over 2640 clips"]:::bad
  D5_SNAPB["BREAK · snapshot rebuild per edit<br>about 72 ms debug"]:::bad
  D5_PROOF["UNQUALIFIED<br>NativeOnly default<br>PROOF_RECORDED = false"]:::gap
  D5_ROUND["ROUND TRIP COST<br>31.64 MiB per 4K frame<br>about 949 MiB per second at 30 FPS<br>illustrative · not measured"]:::warn
  D0["D0 · MASTER INDEX"]:::ok

  D5 --> D5_UI
  D5_UI --> D5_CMD
  D5_CMD --> D5_GATE
  D5_GATE --> D5_ENGINE
  D5_ENGINE --> D5_CLOCK
  D5_CLOCK --> D5_PREROLL
  D5_CLOCK --> D5_SCHED
  D5_PREROLL --> D5_RING
  D5_SCHED --> D5_WORKER
  D5_WORKER --> D5_SNAP
  D5_WORKER --> D5_RING
  D5_WORKER --> D5_SCAN
  D5_WORKER --> D5_SNAPB
  D5_RING --> D5_DELIVERY
  D5_DELIVERY --> D5_DROP
  D5_DELIVERY --> D5_SURFACE
  D5_DELIVERY --> D5_READBACK
  D5_READBACK --> D5_JS
  D5_JS --> D5_STREAM
  D5_STREAM --> D5_ACK
  D5_UI --> D5_SEEK
  D5_SEEK --> D5_WORKER
  D5_SURFACE --> D5_PROOF
  D5_READBACK --> D5_ROUND
  D5 --> D0
```

```mermaid
flowchart TB
  classDef ok fill:#eef2f7,stroke:#4a5568,color:#1a202c
  classDef good fill:#dff3e8,stroke:#207a46,color:#0d3d22
  classDef warn fill:#fff4d6,stroke:#b7791f,color:#5f4200
  classDef measured fill:#e3ecff,stroke:#2b4c9b,color:#0f2557
  classDef bad fill:#ffe3e3,stroke:#c53030,color:#6b1111

  D6["D6 · RENDER AND GPU · wgpu"]:::ok
  D6_EVAL["EvaluatedFrame<br>clips · effects · transforms · text · masks"]:::ok
  D6_GRAPH["RenderGraph builder<br>rebuilt every frame"]:::warn
  D6_VALID["graph validation"]:::ok
  D6_TOPO["topological sort per frame"]:::warn
  D6_EXEC["executor<br>execute_to_textures"]:::good
  D6_PASS["passes<br>fullscreen · composite · blend · WGSL"]:::ok
  D6_FP16["RGBA16F linear premultiplied<br>quality profile · no CPU fallback"]:::ok
  D6_RGBA8["RGBA8 sRGB fast profile"]:::ok
  D6_POOL["texture pool<br>pressure-tier budget"]:::good
  D6_SHADER["ShaderCache"]:::ok
  D6_SUBMIT["one encoder · one submit per frame"]:::good
  D6_READBACK["readback ring 4 slots<br>map + poll wait · 10 s cap"]:::warn
  D6_CANON["CanonicalFrame + PTS<br>tight RGBA8 straight sRGB full range"]:::good
  D6_MEAS["MEASURED · 720p multilayer + effects + grading<br>40.47 ms per frame = 24.7 FPS<br>budget 33.33 ms · 7.14 ms over"]:::measured
  D6_SPLIT["MEASURED split<br>fetch 15.48 · upload 7.98 · compose 8.86<br>readback 5.71 · other 5.65<br>effects 3.17 · grading 1.17 ms"]:::measured
  D6_PCT["upload + readback 13.69 ms = 33.8 percent"]:::measured
  D6_CPU["CPU attach cost<br>graph build + sort every frame<br>not yet measured"]:::warn
  D0["D0 · MASTER INDEX"]:::ok

  D6 --> D6_EVAL
  D6_EVAL --> D6_GRAPH
  D6_GRAPH --> D6_VALID
  D6_VALID --> D6_TOPO
  D6_TOPO --> D6_EXEC
  D6_EXEC --> D6_PASS
  D6_PASS --> D6_FP16
  D6_PASS --> D6_RGBA8
  D6_EXEC --> D6_POOL
  D6_EXEC --> D6_SHADER
  D6_EXEC --> D6_SUBMIT
  D6_PASS --> D6_READBACK
  D6_READBACK --> D6_CANON
  D6_EXEC --> D6_MEAS
  D6_MEAS --> D6_SPLIT
  D6_SPLIT --> D6_PCT
  D6_GRAPH --> D6_CPU
  D6_TOPO --> D6_CPU
  D6 --> D0
```

```mermaid
flowchart TB
  classDef ok fill:#eef2f7,stroke:#4a5568,color:#1a202c
  classDef good fill:#dff3e8,stroke:#207a46,color:#0d3d22
  classDef warn fill:#fff4d6,stroke:#b7791f,color:#5f4200
  classDef bad fill:#ffe3e3,stroke:#c53030,color:#6b1111
  classDef crit fill:#ffd1d1,stroke:#9b1c1c,color:#4d0505,stroke-width:3px
  classDef measured fill:#e3ecff,stroke:#2b4c9b,color:#0f2557
  classDef gap fill:#f1e8ff,stroke:#6b46c1,color:#33205e
  classDef wip fill:#d9f2f2,stroke:#0f766e,color:#083344

  D7["D7 · EXPORT AND MUX"]:::ok
  D7_UI["UI export workspace<br>two live IPC adapters"]:::warn
  D7_CMD["octavius_export_start"]:::ok
  D7_FREEZE["freeze Project clone"]:::warn
  D7_QUEUE["ExportManager FIFO · one worker"]:::ok
  D7_P1["project_to_state<br>render projection"]:::ok
  D7_P2["project_to_audio_snapshot<br>transitions dropped"]:::warn
  D7_PRE["preflight<br>two validators + backend analysis"]:::good
  D7_INIT["GPU device + pipelines init<br>per export"]:::warn
  D7_LOOP["frame loop · sequential<br>evaluate → render → readback → write"]:::bad
  D7_EVAL["evaluate_indexed + evaluate_clip"]:::ok
  D7_GRAPH["RenderGraph per frame"]:::warn
  D7_GPU["GPU execute · one submit"]:::good
  D7_READ["readback / FP16 to RGBA8"]:::warn
  D7_AUDIO["render_audio_streaming<br>per-clip voices · racks · limiter"]:::good
  D7_MUX["ffmpeg stdin rawvideo rgba"]:::ok
  D7_YUV["ffmpeg RGB to YUV + metadata"]:::ok
  D7_VALID["validate · probe + decode middle frame"]:::ok
  D7_PROMOTE["promote work file"]:::ok
  D7_SAVE["copy work file to destination"]:::warn
  D7_DONE["octavius://export-done"]:::ok
  D7_SEQ["MEASURED · sequential pipeline<br>40.47 ms per 720p multilayer frame<br>24.7 FPS · budget 33.33 ms"]:::crit
  D7_INITM["MEASURED · GPU init 649-1535 ms per job"]:::measured
  D7_CANCEL["BREAK · cancel only at frame boundaries<br>frame token not linked"]:::warn
  D7_COPY["INEFFICIENCY · second full file copy"]:::warn
  D7_SAVE_SUS["SUSPECTED · save assumes .mp4<br>worker may write .mov .webm .mkv"]:::gap
  D7_AUDIOPRE["BREAK · audio pre-pass decodes clip<br>then streaming decodes it again"]:::bad
  D7_VALIDWIP["FIXED IN WIP · 1440p/4K validator<br>was capped at 1920 px"]:::wip
  D7_ROLLWIP["FIXED IN WIP · roll edit panic<br>checked clamp returns Err"]:::wip
  D0["D0 · MASTER INDEX"]:::ok

  D7 --> D7_UI
  D7_UI --> D7_CMD
  D7_CMD --> D7_FREEZE
  D7_FREEZE --> D7_QUEUE
  D7_QUEUE --> D7_P1
  D7_QUEUE --> D7_P2
  D7_P1 --> D7_PRE
  D7_P2 --> D7_PRE
  D7_PRE --> D7_INIT
  D7_INIT --> D7_LOOP
  D7_LOOP --> D7_EVAL
  D7_EVAL --> D7_GRAPH
  D7_GRAPH --> D7_GPU
  D7_GPU --> D7_READ
  D7_READ --> D7_MUX
  D7_AUDIO --> D7_MUX
  D7_MUX --> D7_YUV
  D7_YUV --> D7_VALID
  D7_VALID --> D7_PROMOTE
  D7_PROMOTE --> D7_SAVE
  D7_SAVE --> D7_DONE
  D7_LOOP --> D7_SEQ
  D7_INIT --> D7_INITM
  D7_LOOP --> D7_CANCEL
  D7_SAVE --> D7_COPY
  D7_SAVE --> D7_SAVE_SUS
  D7_AUDIO --> D7_AUDIOPRE
  D7_VALID --> D7_VALIDWIP
  D7_LOOP --> D7_ROLLWIP
  D7 --> D0
```

```mermaid
flowchart TB
  classDef ok fill:#eef2f7,stroke:#4a5568,color:#1a202c
  classDef good fill:#dff3e8,stroke:#207a46,color:#0d3d22
  classDef warn fill:#fff4d6,stroke:#b7791f,color:#5f4200
  classDef bad fill:#ffe3e3,stroke:#c53030,color:#6b1111
  classDef measured fill:#e3ecff,stroke:#2b4c9b,color:#0f2557

  D8["D8 · AUDIO"]:::ok
  subgraph LIVE["Live session · octavius-playback"]
    D8_IPC["36 audio commands"]:::ok
    D8_SESSION["AudioSession<br>render worker"]:::good
    D8_PREP["prepare dry clip<br>decode · rubato 48 kHz · trim · rate<br>stereo · rack · volume pan fades"]:::ok
    D8_CACHE["AudioClipReuseCache<br>process-global · whole clips"]:::warn
    D8_MIX["128-frame block mix"]:::ok
    D8_RACK["live rack pass"]:::warn
    D8_LIM["MasterTruePeakLimiter"]:::good
    D8_RATE["windowed-sinc rate conversion<br>after limiter · live only"]:::warn
    D8_RING["PcmRing lock-free"]:::good
    D8_CPAL["cpal device callback"]:::good
  end
  subgraph EXPORT_A["Export audio"]
    D8_STREAM["render_audio_streaming<br>bounded windows · rubato state"]:::good
    D8_REF["render_audio<br>whole timeline buffered · legacy"]:::warn
  end
  subgraph LAB["Audio Lab"]
    D8_LAB["octavius-audio-lab-core"]:::ok
    D8_DSP["soundcraft-dsp chain"]:::ok
  end
  D8_RACKDUP["DUPLICATION<br>same clip through offline rack<br>and streaming rack"]:::warn
  D8_WINDOW["INEFFICIENCY<br>250 ms re-decoded at each window edge"]:::warn
  D8_PCM["INEFFICIENCY<br>PCM deep clone on cache hit<br>and again in render"]:::warn
  D8_MIX2["DUPLICATION<br>two full mixers · parity test-locked"]:::warn
  D8_SINK["LEGACY<br>PreviewAudioSink still locked by transport"]:::warn
  D0["D0 · MASTER INDEX"]:::ok

  D8 --> LIVE
  D8 --> EXPORT_A
  D8 --> LAB
  D8_IPC --> D8_SESSION
  D8_SESSION --> D8_PREP
  D8_PREP --> D8_CACHE
  D8_CACHE --> D8_MIX
  D8_MIX --> D8_RACK
  D8_RACK --> D8_LIM
  D8_LIM --> D8_RATE
  D8_RATE --> D8_RING
  D8_RING --> D8_CPAL
  D8_MIX --> D8_RACKDUP
  D8_PREP --> D8_WINDOW
  D8_CACHE --> D8_PCM
  D8_STREAM --> D8_MIX2
  D8_REF --> D8_MIX2
  D8_SESSION --> D8_SINK
  D8_LAB --> D8_DSP
  D8 --> D0
```

```mermaid
flowchart TB
  classDef ok fill:#eef2f7,stroke:#4a5568,color:#1a202c
  classDef good fill:#dff3e8,stroke:#207a46,color:#0d3d22
  classDef warn fill:#fff4d6,stroke:#b7791f,color:#5f4200
  classDef bad fill:#ffe3e3,stroke:#c53030,color:#6b1111

  D9["D9 · TEXT AND CAPTIONS"]:::ok
  subgraph GEN["Caption generation · octavius-captions"]
    D9_WAV["ffmpeg → 16 kHz mono WAV"]:::ok
    D9_QUALITY["measure audio quality<br>adaptive thresholds"]:::ok
    D9_CHUNK["overlap chunks → transcribe<br>word evidence"]:::ok
    D9_LANG["language detect → filler removal<br>LLM refine → hallucination check"]:::ok
    D9_VALIDATE["validate chunk → score<br>merge → sentence split"]:::ok
    D9_ALIGN["alignment → drift clamp<br>power words"]:::ok
    D9_LAYERS["CaptionLayer → caption clips"]:::ok
  end
  subgraph PAINT["Text rendering · shared by preview and export"]
    D9_IR["evaluate_typography → TextRenderIR"]:::ok
    D9_LAYOUT["layout · rustybuzz shaping<br>measure_styled"]:::ok
    D9_SKIA["render_text · Skia backend<br>TextBlob per word"]:::ok
    D9_SURF["raster surface cache<br>typeface cache"]:::ok
    D9_COMP["composite text clip → GPU"]:::ok
  end
  D9_TS["TS caption preview<br>DOM + CSS layout"]:::warn
  D9_REPEAT["BREAK · per-frame re-shape and re-raster<br>no shaped-run or glyph-mask cache<br>transform-only animation pays full cost"]:::bad
  D9_TWO["DUPLICATION<br>two caption layout engines<br>TS DOM vs Rust typography"]:::warn
  D9_SHARE["GOOD · one text renderer<br>preview and export both reach render_text"]:::good
  D0["D0 · MASTER INDEX"]:::ok

  D9 --> GEN
  D9 --> PAINT
  D9_WAV --> D9_QUALITY
  D9_QUALITY --> D9_CHUNK
  D9_CHUNK --> D9_LANG
  D9_LANG --> D9_VALIDATE
  D9_VALIDATE --> D9_ALIGN
  D9_ALIGN --> D9_LAYERS
  D9_LAYERS --> D9_TS
  D9_LAYERS --> D9_IR
  D9_IR --> D9_LAYOUT
  D9_LAYOUT --> D9_SKIA
  D9_SKIA --> D9_SURF
  D9_SURF --> D9_COMP
  D9_SKIA --> D9_REPEAT
  D9_LAYOUT --> D9_REPEAT
  D9_TS --> D9_TWO
  D9_LAYOUT --> D9_TWO
  D9_SKIA --> D9_SHARE
  D9 --> D0
```

```mermaid
flowchart TB
  classDef ok fill:#eef2f7,stroke:#4a5568,color:#1a202c
  classDef good fill:#dff3e8,stroke:#207a46,color:#0d3d22
  classDef warn fill:#fff4d6,stroke:#b7791f,color:#5f4200
  classDef wip fill:#d9f2f2,stroke:#0f766e,color:#083344

  D10["D10 · CACHES AND RESOURCES"]:::ok
  D10_PRESS["resource_pressure authority<br>Normal / Elevated / Critical"]:::good
  D10_ACCT["SubsystemAccounting per resource"]:::good
  D10_GOV["resource governor 500 ms<br>reclaim at most every 4 s"]:::good
  D10_TEL["telemetry ring 2048 samples<br>about 17 minutes"]:::warn
  subgraph CACHES["Cache owners and bounds"]
    D10_FRAME["FrameCache · 60 frames / 128 MiB"]:::ok
    D10_SNAP["SnapshotCache · generation + revision"]:::ok
    D10_FAST["FastPathCache"]:::ok
    D10_PREVIEW["PCACHE segment store<br>index authoritative"]:::good
    D10_TABLE["ChunkStatusTable immutable"]:::good
    D10_QUEUE["bake queue · one queue"]:::good
    D10_MATTE["MatteCache"]:::wip
    D10_TEMP["TemporalFrameCache"]:::warn
    D10_DECAUD["DecodedAudioCache · 128 MB LRU"]:::warn
    D10_SHADER["ShaderCache"]:::ok
    D10_WAVE["WaveformCache"]:::warn
    D10_CONTENT["ContentCache"]:::ok
    D10_POOL["GPU texture pool"]:::good
    D10_RB["ReadbackRing · 4 slots"]:::warn
    D10_AUDWIN["export audio window"]:::good
    D10_RC["renderer frame cache"]:::good
  end
  D10_MATTE_WIP["FIXED IN WIP · MatteCache budget<br>64 MiB · tiers half and quarter<br>LRU · admission · not committed"]:::wip
  D10_TEMP_COPY["INEFFICIENCY<br>full frame clone on hit"]:::warn
  D10_DECAUD_COPY["INEFFICIENCY<br>Arc stored · deep clone returned"]:::warn
  D10_RB_GAP["ACCOUNTING GAP<br>in-flight buffers not counted"]:::warn
  D10_BAKE["UNPROVEN<br>bake isolated from governor step-down"]:::warn
  D0["D0 · MASTER INDEX"]:::ok

  D10 --> D10_PRESS
  D10_PRESS --> D10_ACCT
  D10 --> D10_GOV
  D10_GOV --> D10_PRESS
  D10_GOV --> D10_TEL
  D10 --> CACHES
  D10_PRESS --> D10_POOL
  D10_PRESS --> D10_AUDWIN
  D10_PRESS --> D10_RC
  D10_PRESS --> D10_MATTE
  D10_MATTE --> D10_MATTE_WIP
  D10_TEMP --> D10_TEMP_COPY
  D10_DECAUD --> D10_DECAUD_COPY
  D10_RB --> D10_RB_GAP
  D10_QUEUE --> D10_BAKE
  D10 --> D0
```

```mermaid
flowchart TB
  classDef ok fill:#eef2f7,stroke:#4a5568,color:#1a202c
  classDef good fill:#dff3e8,stroke:#207a46,color:#0d3d22
  classDef warn fill:#fff4d6,stroke:#b7791f,color:#5f4200
  classDef gap fill:#f1e8ff,stroke:#6b46c1,color:#33205e

  D11["D11 · AI · CLIPPING · BROWSER"]:::ok
  subgraph AI["AI gateway · apps/desktop/src-tauri/src/ai"]
    D11_GW["gateway<br>config · discover · generate · http<br>probe · stream · stream sink · stats"]:::ok
    D11_PROV["providers"]:::ok
    D11_CRED["credentials"]:::ok
    D11_SEC["security"]:::ok
    D11_TRACE["trace"]:::ok
    D11_STREAM["streaming events"]:::ok
    D11_SDK["frontend ai SDK + openai-compatible<br>declared dependency"]:::gap
  end
  subgraph CLIP["Clipping · octavius-clipping 24 files"]
    D11_CAND["candidates · features · ranking"]:::ok
    D11_STORY["story · semantic · confidence"]:::ok
    D11_COMPOSE["composer · render · segment · timebase"]:::ok
    D11_IMPORT["clipping import command<br>reaches commit_external_drop"]:::ok
  end
  subgraph BR["Browser agent · embedded Chromium"]
    D11_CHROME["chromium host"]:::ok
    D11_CDP["CDP"]:::ok
    D11_PERCEPT["perception"]:::ok
    D11_RUNTIME["runtime"]:::ok
    D11_CMDS["38 browser commands registered"]:::ok
  end
  D11_MASK["mask-intel segmentation<br>MediaPipe tasks-vision declared"]:::gap
  D11_MODELS["model loading and caching<br>runtime model choice NOT established"]:::gap
  D0["D0 · MASTER INDEX"]:::ok

  D11 --> AI
  D11 --> CLIP
  D11 --> BR
  D11_GW --> D11_PROV
  D11_GW --> D11_CRED
  D11_GW --> D11_SEC
  D11_GW --> D11_TRACE
  D11_GW --> D11_STREAM
  D11_SDK -.-> D11_GW
  D11_CAND --> D11_STORY
  D11_STORY --> D11_COMPOSE
  D11_COMPOSE --> D11_IMPORT
  D11_CHROME --> D11_CDP
  D11_CDP --> D11_PERCEPT
  D11_PERCEPT --> D11_RUNTIME
  D11_RUNTIME --> D11_CMDS
  D11_MASK --> D11_MODELS
  D11 --> D0
```

```mermaid
flowchart TB
  classDef bad fill:#ffe3e3,stroke:#c53030,color:#6b1111
  classDef crit fill:#ffd1d1,stroke:#9b1c1c,color:#4d0505,stroke-width:3px
  classDef measured fill:#e3ecff,stroke:#2b4c9b,color:#0f2557
  classDef warn fill:#fff4d6,stroke:#b7791f,color:#5f4200
  classDef wip fill:#d9f2f2,stroke:#0f766e,color:#083344
  classDef gap fill:#f1e8ff,stroke:#6b46c1,color:#33205e
  classDef ok fill:#eef2f7,stroke:#4a5568,color:#1a202c

  D12["D12 · BREAKPOINT REGISTER<br>every confirmed break with its class"]:::ok
  D12_PERF["PERFORMANCE"]:::ok
  D12_CORRECT["CORRECTNESS"]:::ok
  D12_RESOURCE["RESOURCE SAFETY"]:::ok
  D12_ARCH["ARCHITECTURE AND INTEGRATION"]:::ok
  D12_PROOF["UNPROVEN OR UNQUALIFIED"]:::ok

  B1["Decoder aggregate ceiling ignores CPU<br>p95 3,577 ms at 12 streams"]:::crit
  B2["Export loop is sequential<br>40.47 ms per 720p multilayer frame<br>24.7 FPS vs 33.33 ms budget"]:::crit
  B3["History snapshot fallback<br>56.389 ms vs 4.345 ms<br>96-152 ms on 4-hour ops"]:::bad
  B4["Media Panel re-hashes every upload<br>cost grows with library"]:::bad
  B5["Text re-shaped and re-rasterized per frame"]:::bad
  B6["RenderGraph rebuilt per frame<br>cost unmeasured"]:::warn
  B7["Full clip scan per live frame"]:::bad
  B8["Snapshot rebuild about 72 ms per edit"]:::bad
  B9["Canvas GPU → CPU → JS → GPU round trip<br>31.64 MiB per 4K frame"]:::bad

  C1["1 ULP undo drift"]:::crit
  C2["1440p/4K rejected by validator<br>FIXED IN WIP"]:::wip
  C3["Roll edit clamp panic<br>FIXED IN WIP"]:::wip
  C4["Mid-frame cancellation not linked"]:::warn
  C5["Non-MP4 save suspected"]:::gap

  R1["MatteCache budget<br>FIXED IN WIP · not committed"]:::wip
  R2["ReadbackRing in-flight accounting"]:::warn
  R3["TemporalFrameCache full clone"]:::warn
  R4["DecodedAudioCache deep clone"]:::warn
  R5["Telemetry 17 minutes for a 4-hour run"]:::warn
  R6["P-3 bake isolated from governor"]:::gap

  A1["VCS disabled in shell · 34 commands error<br>candidate pipeline unreachable"]:::gap
  A2["Two media inventories · two persistence stores"]:::warn
  A3["Audio decoded several times<br>waveform cached in three layers"]:::warn
  A4["Two full audio mixers"]:::warn
  A5["Two caption layout engines"]:::warn
  A6["Two keyframe samplers"]:::warn
  A7["Two export loops · two job managers<br>two UI adapters"]:::warn
  A8["12 TS import cycles · 619 files over 400 lines"]:::warn

  U1["Native preview proof not recorded<br>PROOF_RECORDED = false"]:::gap
  U2["FP16 quality path not benchmarked<br>24.7 FPS was RGBA8 fast"]:::gap
  U3["4-hour playback and export not qualified<br>media references unbound"]:::gap
  U4["No 4-hour memory curve<br>8 GB sufficiency undecided"]:::gap

  T["EVIDENCE · 2184 unit tests passed<br>0 production failures confirmed<br>3 ignored · 3 parallel audio failures"]:::measured

  D12 --> D12_PERF
  D12 --> D12_CORRECT
  D12 --> D12_RESOURCE
  D12 --> D12_ARCH
  D12 --> D12_PROOF
  D12_PERF --> B1
  D12_PERF --> B2
  D12_PERF --> B3
  D12_PERF --> B4
  D12_PERF --> B5
  D12_PERF --> B6
  D12_PERF --> B7
  D12_PERF --> B8
  D12_PERF --> B9
  D12_CORRECT --> C1
  D12_CORRECT --> C2
  D12_CORRECT --> C3
  D12_CORRECT --> C4
  D12_CORRECT --> C5
  D12_RESOURCE --> R1
  D12_RESOURCE --> R2
  D12_RESOURCE --> R3
  D12_RESOURCE --> R4
  D12_RESOURCE --> R5
  D12_RESOURCE --> R6
  D12_ARCH --> A1
  D12_ARCH --> A2
  D12_ARCH --> A3
  D12_ARCH --> A4
  D12_ARCH --> A5
  D12_ARCH --> A6
  D12_ARCH --> A7
  D12_ARCH --> A8
  D12_PROOF --> U1
  D12_PROOF --> U2
  D12_PROOF --> U3
  D12_PROOF --> U4
  T -.->|"evidence for"| B1
  T -.->|"evidence for"| B2
  T -.->|"evidence for"| B3
  T -.->|"evidence for"| C2
  T -.->|"evidence for"| U2
  D12 --> D0["D0 · MASTER INDEX"]:::ok
```
