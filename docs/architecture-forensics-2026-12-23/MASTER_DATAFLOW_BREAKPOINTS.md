# Octavius Studio — Master Data-Flow and Breakpoint Diagram

```mermaid
flowchart TB
  %% ================= STYLES =================
  classDef good fill:#dff3e8,stroke:#207a46,color:#0d3d22
  classDef ok fill:#eef2f7,stroke:#4a5568,color:#1a202c
  classDef warn fill:#fff4d6,stroke:#b7791f,color:#5f4200
  classDef bad fill:#ffe3e3,stroke:#c53030,color:#6b1111
  classDef crit fill:#ffd1d1,stroke:#9b1c1c,color:#4d0505,stroke-width:3px
  classDef measured fill:#e3ecff,stroke:#2b4c9b,color:#0f2557
  classDef gap fill:#f1e8ff,stroke:#6b46c1,color:#33205e

  %% ================= 1 · USER ACTIONS =================
  subgraph S1["1 · WHAT THE USER DOES"]
    U_IMPORT["Import media"]:::ok
    U_EDIT["Edit timeline"]:::ok
    U_PREV["Watch preview"]:::ok
    U_EXPORT["Start export"]:::ok
  end

  %% ================= 2 · IPC BOUNDARY =================
  subgraph S2["2 · IPC BOUNDARY"]
    IPC["Tauri IPC<br/>274 octavius commands registered<br/>bridge gate says 261 defined = 261 registered"]:::ok
    STATE["AppState<br/>ONE authoritative Rust Store<br/>ONE playback clock<br/>ONE preview pipeline"]:::good
  end

  %% ================= 3 · PROJECT STATE =================
  subgraph S3["3 · PROJECT STATE AND HISTORY"]
    STORE["Rust Store · AUTHORITATIVE<br/>project + history + clipboard + revision"]:::good
    TSSTORE["TS EngineStore · mirror<br/>React renders from it"]:::ok
    DISPATCH["octavius_dispatch<br/>one controlled native API"]:::ok
    EVT["octavius://project-changed<br/>revision + changed slices"]:::ok
    MIRROR_NOTE["NOT A DEFECT BY ITSELF<br/>the TS mirror is a deliberate contract<br/>the Rust Store stays the writer"]:::good
    HIST["SRC + TEST · PROBLEM<br/>history falls back to full project snapshots<br/>when an edit has no compact delta path"]:::bad
    HIST_NUM["TEST · MEASURED · 2000 clips debug<br/>dispatch 56.389 ms vs 4.345 ms<br/>history 866,240 B vs 2,494 B<br/>undo p50 79.745 ms vs 0.317 ms"]:::measured
    HIST_4H["TEST · MEASURED · 4-hour project<br/>ADD_EFFECT · REMOVE_EFFECT · TOGGLE_EFFECT<br/>keyframes · ROLL · SLIP · SLIDE<br/>96–152 ms median · max 292.6 ms"]:::measured
    HIST_WHY["CAUSE<br/>whole Project cloned twice<br/>serialized to JSON and parsed back"]:::warn
    HIST_RESULT["CONSEQUENCE<br/>one small edit costs project-sized work<br/>the editor stalls on ordinary operations"]:::bad
    FP_DRIFT["TEST · CORRECTNESS DEFECT<br/>undo and redo shift values by 1 ULP<br/>JSON floats lack round-trip fidelity"]:::crit
    ROLL_PANIC["TEST · CORRECTNESS DEFECT<br/>roll edit on short clips<br/>min becomes greater than max<br/>clamp panics"]:::crit
    VCS["ANALYZER · INTEGRATION GAP<br/>VCS_ENABLED = false<br/>34 VCS commands return an error"]:::gap
    VCS_NOTE["WHAT IT DOES NOT MEAN<br/>Store history and the recovery session<br/>are separate mechanisms and still work"]:::ok
  end

  %% ================= 4 · MEDIA INGESTION =================
  subgraph S4["4 · MEDIA INGESTION AND LIBRARY"]
    M_PICK["Pick a file"]:::ok
    M_IMPORT["octavius_import_media<br/>copy + SHA-256 in ONE pass<br/>probe once"]:::good
    M_ASSET["content-addressed asset<br/>project assets hash16.ext"]:::good
    M_COMMIT["ADD_MEDIA_ASSET<br/>into the Rust Store"]:::ok
    M_PANEL["Media Panel"]:::ok
    M_REPROBE["SRC + TECH · PROBLEM<br/>panel re-checks on every upload change<br/>full file re-hash + ffprobe again<br/>the hash result is thrown away"]:::bad
    M_REPROBE_RESULT["CONSEQUENCE · NOT YET MEASURED<br/>importing one file into a big library<br/>can re-read all existing media<br/>cost grows with library size"]:::warn
    M_TWO["DUPLICATE STATE<br/>uploads list AND media_assets list<br/>both are saved to disk"]:::warn
    M_META["DUPLICATE METADATA<br/>duration width height fps stored flat<br/>and stored again inside the probe object"]:::warn
    M_AUDIO_EXT["video import also extracts a WAV<br/>video clip muted · linked audio clip"]:::warn
    M_AUDIO_DEC["audio decoded several times<br/>extraction · waveform · mixer"]:::warn
    M_WAVE["waveform cached in THREE layers<br/>Rust envelope · TS peaks · TS AudioData"]:::warn
    M_PROBE_OVER["DATA ISSUE<br/>extracted audio replaces its probe<br/>with only extracted_from"]:::warn
  end

  %% ================= 5 · DECODING =================
  subgraph S5["5 · DECODING"]
    D_WINDOW["decoder window admission<br/>1–4 per provider<br/>global 16 / 8 / 4 by pressure"]:::good
    D_CPU["target machine<br/>i5-10300H · 4 cores / 8 threads"]:::ok
    D_MEAS["TEST · MEASURED BOTTLENECK · software decode<br/>1 stream p95 18.5 ms<br/>4 streams p95 64 ms<br/>8 streams p95 142 ms<br/>12 streams p95 3577 ms"]:::measured
    D_SEEK["TEST · MEASURED seek p50<br/>1 stream 297 ms<br/>4 streams 959 ms<br/>8 streams 2484 ms<br/>12 streams 2790 ms"]:::measured
    D_WHY["CAUSE<br/>each stream is an ffmpeg child<br/>about 2 decode threads + reader thread<br/>+ pixel conversion + pipe copies"]:::warn
    D_RESULT["CONSEQUENCE<br/>preview misses frame deadlines<br/>the more tracks the worse it gets"]:::bad
    D_HW["TEST · MEASURED · hardware decode = 0.21x<br/>because frames must return to CPU RGBA"]:::measured
  end

  %% ================= 6 · PLAYBACK AND DELIVERY =================
  subgraph S6["6 · PLAYBACK AND DELIVERY"]
    P_CLOCK["playback clock · 8 ms tick"]:::ok
    P_SCHED["scheduler · newest wins · one atomic slot"]:::good
    P_RENDER["render worker"]:::ok
    P_RING["PreviewRing · 4–8 slots"]:::good
    P_DELIVERY["delivery · checks generation + revision"]:::good
    P_SURFACE["NATIVE SURFACE PATH<br/>GPU texture stays on the GPU<br/>no readback"]:::good
    P_CANVAS["TECH · PROBLEM · CANVAS PATH<br/>GPU to CPU readback → JS → GPU upload"]:::bad
    P_CANVAS_NUM["31.64 MiB per 4K frame<br/>about 949 MiB per second at 30 FPS<br/>illustrative · not measured on Octavius"]:::measured
    P_PROOF["SRC · UNQUALIFIED<br/>PREVIEW_DEFAULT = NativeOnly<br/>but PROOF_RECORDED = false"]:::gap
    P_SCAN["TEST · PROBLEM<br/>full scan on every live frame<br/>collect_skipped walks all 2640 clips<br/>even when the frame cache hits"]:::bad
    P_SNAP["TEST · PROBLEM<br/>project_to_state rebuilds all 2640<br/>snapshot clips on a render edit<br/>about 72 ms in debug"]:::bad
  end

  %% ================= 7 · RENDER AND GPU =================
  subgraph S7["7 · RENDER AND GPU"]
    R_EVAL["evaluate the frame at time t"]:::ok
    R_GRAPH["TECH + SRC · SUSPECTED<br/>RenderGraph rebuilt EVERY frame"]:::warn
    R_GPU["GPU executor<br/>topological sort · one submit per frame"]:::good
    R_READ["readback at the delivery boundary"]:::ok
    R_MEAS["TEST · MEASURED · 720p multilayer + effects + grading<br/>40.47 ms per frame = 24.7 FPS<br/>30 FPS budget = 33.33 ms<br/>7.14 ms OVER budget"]:::measured
    R_SPLIT["TEST · MEASURED split per frame<br/>media fetch 15.48 ms<br/>upload 7.98 ms<br/>compose 8.86 ms<br/>readback 5.71 ms<br/>other 5.65 ms<br/>effects 3.17 ms<br/>grading 1.17 ms"]:::measured
    R_PCT["TEST · upload + readback = 13.69 ms<br/>= 33.8 percent of render time"]:::measured
    R_RESULT["CONSEQUENCE<br/>720p multilayer is already under 30 FPS<br/>before UI and delivery cost"]:::bad
    R_TEXT["SRC + TECH · PROBLEM<br/>text rebuilt every frame<br/>every word re-shaped · new TextBlob<br/>no shaped-run or glyph cache"]:::bad
    R_TEXT_RES["CONSEQUENCE<br/>moving a caption costs the same as<br/>re-laying out and re-rasterizing it"]:::warn
  end

  %% ================= 8 · EXPORT =================
  subgraph S8["8 · EXPORT"]
    X_START["octavius_export_start"]:::ok
    X_FREEZE["freeze a Project clone"]:::warn
    X_QUEUE["ExportManager FIFO queue"]:::ok
    X_PROJ["TWO projections of ONE project<br/>render state + audio snapshot<br/>the audio snapshot drops transitions"]:::warn
    X_INIT["TEST · MEASURED · GPU init per export<br/>649–1535 ms"]:::measured
    X_LOOP["PROBLEM · frame loop is SEQUENTIAL<br/>decode → upload → render → readback → mux<br/>no overlap between stages"]:::bad
    X_MUX["ffmpeg muxer<br/>RGBA in · RGB to YUV inside ffmpeg"]:::ok
    X_VALID["validate the finished file"]:::ok
    X_VALID_BUG["TEST · P0 DEFECT · high resolution rejected<br/>validator opens the output with the<br/>preview decoder capped at 1920 px<br/>1440p expected 14,745,600 B got 8,294,400 B<br/>4K expected 33,177,600 B"]:::crit
    X_VALID_RESULT["CONSEQUENCE<br/>1440p and 4K exports are deleted<br/>even though the encoded file looks correct"]:::bad
    X_AUDIO["TEST · PROBLEM · export audio pre-pass<br/>decodes the whole clip for peak/loudness<br/>then decodes the SAME clip again to stream"]:::bad
    X_COPY["save copies the work file again<br/>work file → destination"]:::warn
    X_CANCEL["SRC · PROBLEM<br/>cancel is checked only at frame boundaries<br/>the frame context token is not linked"]:::warn
    X_SAVE_SUSPECT["SUSPECTED · not confirmed<br/>save path assumes .mp4<br/>the worker may write .mov .webm .mkv"]:::gap
  end

  %% ================= 9 · MEMORY AND RESOURCES =================
  subgraph S9["9 · MEMORY AND RESOURCES"]
    MEM_PRESS["resource pressure · ONE authority<br/>Normal / Elevated / Critical"]:::good
    MEM_MATTE["TEST · RESOURCE GAP · MatteCache<br/>counts bytes but enforces no budget<br/>no admission · no pressure eviction<br/>377 masks in the 4-hour fixture"]:::crit
    MEM_TEMP["TEST · TemporalFrameCache<br/>clones the full frame on a hit"]:::warn
    MEM_AUD["TEST · DecodedAudioCache<br/>stores Arc but returns a deep clone"]:::warn
    MEM_RB["TEST · ReadbackRing<br/>in-flight buffers are not accounted<br/>together with parked slots"]:::warn
    MEM_TEL["TECH · LIMITATION · telemetry ring<br/>2048 samples at 500 ms = about 17 min<br/>too short for a 4-hour run"]:::warn
    MEM_BAKE["TECH · UNPROVEN · P-3 bake isolation<br/>governor step-down cannot reach the bake<br/>bake plus playback is not established"]:::gap
    MEM_RESULT["CONSEQUENCE<br/>no leak is proven yet<br/>but no 4-hour memory curve exists<br/>so 8 GB cannot be declared sufficient"]:::bad
  end

  %% ================= 10 · EVIDENCE AND QUALITY =================
  subgraph S10["10 · EVIDENCE AND QUALITY"]
    T_NUM["TEST · EXECUTED EVIDENCE<br/>2184 unit tests passed<br/>0 production-code failures confirmed<br/>3 ignored · 3 parallel audio failures<br/>audio tests pass when serialized"]:::measured
    T_LIMIT["TEST · LIMITATION<br/>2.15 GiB free RAM at start<br/>full release workspace build could not run<br/>pre-built binaries were used<br/>live Tauri and WebView2 session not tested<br/>executable provenance at HEAD not fully established"]:::warn
    Q_FP16["TEST · UNPROVEN<br/>24.7 FPS was measured on Rgba8Fast<br/>the full FP16 quality path was not benchmarked"]:::gap
    Q_4H["TEST · 4-HOUR PROJECT · structure verified<br/>2640 clips · 16 tracks · 1760 effects<br/>377 masks · 528 keyframes · 960 captions<br/>playback and export NOT qualified<br/>media references are unbound"]:::measured
  end

  %% ================= 11 · LEGEND =================
  subgraph S11["11 · HOW TO READ THIS DIAGRAM"]
    L1["WORKING AS DESIGNED"]:::good
    L2["PROBLEM · confirmed by source or test"]:::bad
    L3["CRITICAL · correctness defect or P0"]:::crit
    L4["MEASURED NUMBER"]:::measured
    L5["CAUSE OR CONSEQUENCE"]:::warn
    L6["UNPROVEN OR GAP · needs measurement"]:::gap
  end

  %% ================= MAIN FLOW =================
  U_IMPORT --> IPC
  U_EDIT --> IPC
  U_PREV --> IPC
  U_EXPORT --> IPC
  IPC --> STATE
  STATE --> STORE
  STATE --> P_CLOCK
  STATE --> X_START

  %% state and history
  U_EDIT --> TSSTORE
  TSSTORE -->|"optimistic preview"| DISPATCH
  DISPATCH --> STORE
  STORE <-->|"authority + revision"| TSSTORE
  STORE --> EVT
  EVT --> TSSTORE
  TSSTORE --- MIRROR_NOTE
  DISPATCH --> HIST
  HIST -->|"no compact delta path"| HIST_NUM
  HIST --> HIST_4H
  HIST --> HIST_WHY
  HIST_WHY --> HIST_RESULT
  HIST --> FP_DRIFT
  HIST --> ROLL_PANIC
  STORE -.->|"would live here"| VCS
  VCS --- VCS_NOTE

  %% media
  U_IMPORT --> M_PICK
  M_PICK --> M_IMPORT
  M_IMPORT --> M_ASSET
  M_ASSET --> M_COMMIT
  M_COMMIT --> STORE
  M_COMMIT --> M_PANEL
  M_PANEL -->|"every upload change"| M_REPROBE
  M_REPROBE --> M_REPROBE_RESULT
  M_COMMIT --> M_TWO
  M_COMMIT --> M_META
  M_PANEL --> M_AUDIO_EXT
  M_AUDIO_EXT --> M_AUDIO_DEC
  M_AUDIO_DEC --> M_WAVE
  M_AUDIO_EXT --> M_PROBE_OVER

  %% decoding
  P_RENDER --> D_WINDOW
  D_WINDOW --> D_MEAS
  D_WINDOW --> D_SEEK
  D_CPU --> D_MEAS
  D_MEAS --> D_WHY
  D_MEAS --> D_RESULT
  D_SEEK --> D_RESULT
  D_HW --> D_RESULT

  %% playback
  P_CLOCK --> P_SCHED
  P_SCHED --> P_RENDER
  P_RENDER --> P_RING
  P_RING --> P_DELIVERY
  P_DELIVERY -->|"surface active"| P_SURFACE
  P_DELIVERY -->|"otherwise"| P_CANVAS
  P_CANVAS --> P_CANVAS_NUM
  P_DELIVERY --> P_PROOF
  P_RENDER --> P_SCAN
  P_RENDER --> P_SNAP

  %% render
  P_RENDER --> R_EVAL
  R_EVAL --> R_GRAPH
  R_GRAPH --> R_GPU
  R_GPU --> R_READ
  R_GPU --> R_MEAS
  R_MEAS --> R_SPLIT
  R_SPLIT --> R_PCT
  R_MEAS --> R_RESULT
  R_EVAL --> R_TEXT
  R_TEXT --> R_TEXT_RES
  R_READ --> P_RING

  %% export
  U_EXPORT --> X_START
  X_START --> X_FREEZE
  STORE --> X_FREEZE
  X_FREEZE --> X_QUEUE
  X_QUEUE --> X_PROJ
  X_PROJ --> X_INIT
  X_INIT --> X_LOOP
  X_LOOP --> R_EVAL
  X_LOOP --> X_MUX
  X_AUDIO --> X_MUX
  X_MUX --> X_VALID
  X_VALID --> X_VALID_BUG
  X_VALID_BUG --> X_VALID_RESULT
  X_MUX --> X_COPY
  X_LOOP --> X_CANCEL
  X_MUX --> X_SAVE_SUSPECT

  %% memory
  MEM_PRESS --> D_WINDOW
  MEM_PRESS --> MEM_MATTE
  MEM_MATTE --> MEM_RESULT
  MEM_TEMP --> MEM_RESULT
  MEM_AUD --> MEM_RESULT
  MEM_RB --> MEM_RESULT
  MEM_TEL --> MEM_RESULT
  MEM_BAKE --> MEM_RESULT

  %% evidence
  T_NUM --> T_LIMIT
  T_NUM -.->|"evidence for"| HIST_NUM
  T_NUM -.->|"evidence for"| D_MEAS
  T_NUM -.->|"evidence for"| R_MEAS
  T_NUM -.->|"evidence for"| X_VALID_BUG
  T_LIMIT --> Q_FP16
  R_MEAS --> Q_FP16
  Q_4H --> MEM_RESULT
```
