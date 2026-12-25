# Octavius Studio — Deep Architecture Map · Every Layer · Every Node · Every Breakpoint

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
  classDef wip fill:#d9f2f2,stroke:#0f766e,color:#083344

  %% =====================================================================
  %% L0 · PRODUCT POSITION
  %% =====================================================================
  subgraph L0["L0 · PRODUCT POSITION · what a professional NLE for movies must deliver"]
    V_POS["Professional NLE · movies and episodic<br/>multi-track · long timelines · finishing"]:::ok
    V_PREC["PRECISION requirement<br/>frame-exact rational time · exact undo"]:::ok
    V_QUAL["QUALITY requirement<br/>full FP16 working path · HDR · 10-bit"]:::ok
    V_PERF["PERFORMANCE requirement<br/>30 and 60 FPS with real effect stacks"]:::ok
    V_REL["RELIABILITY requirement<br/>4-hour projects · crash recovery"]:::ok
  end

  subgraph L0B["L0B · PRODUCT SURFACES · the professional user's entry points"]
    P_IMPORT["Media bin and import"]:::ok
    P_TIMELINE["Timeline and trim tools"]:::ok
    P_MONITOR["Program and Source monitor"]:::ok
    P_INSPECT["Inspector · effects · keyframes · curves · color"]:::ok
    P_TEXT["Text · captions · subtitles"]:::ok
    P_AUDIO["Audio mixer · live session"]:::ok
    P_EXPORT["Export and delivery"]:::ok
    P_PROJECT["Project · save · versions · recovery"]:::ok
  end

  %% =====================================================================
  %% L1 · FRONTEND
  %% =====================================================================
  subgraph L1["L1 · FRONTEND · Next.js + React + TypeScript · apps/editor-ui"]
    UI_APP["Next.js app router<br/>layout · page · edit · export"]:::ok
    UI_EDITOR["editor.tsx · editor workspace"]:::ok
    UI_TSSTORE["engine-core store.ts<br/>optimistic mirror + history"]:::ok
    UI_REDUCER["engine-core reducer.ts<br/>same semantics as Rust reducer"]:::ok
    UI_CMDS["commands part_01-03<br/>EditorCommand builders"]:::ok
    UI_FACADE["bridge dispatch-facade.ts<br/>routes local + native"]:::ok
    UI_EVENTS["native-event-bridge.ts<br/>Tauri invoke and events"]:::ok
    UI_REV["native revision mirror<br/>debounce 120 ms · throttle 33 ms"]:::ok
    UI_CANVAS["preview canvas · WebGPU"]:::ok
    UI_TIMELINE["timeline.tsx + tracks layer<br/>virtualized horizontal viewport"]:::ok
    UI_PANEL["project panel · media bin<br/>reads TS uploads"]:::ok
    UI_KF["keyframe engine + curve graph<br/>WASM easing from ner-curves"]:::ok
    UI_CAPTION["caption preview<br/>DOM + CSS layout"]:::ok
    UI_EXPORT["export workspace + render adapters<br/>TWO live IPC adapters"]:::warn
  end

  %% =====================================================================
  %% L2 · IPC
  %% =====================================================================
  subgraph L2["L2 · IPC BOUNDARY · Tauri command surface"]
    IPC_INVOKE["invoke command string<br/>274 octavius commands registered"]:::ok
    IPC_REG["generate_handler macro<br/>bridge gate 261 defined = 261 registered"]:::good
    IPC_CHANNEL["Channel frame delivery<br/>bounded in-flight bytes"]:::good
    IPC_EVENTS["events · project-changed · playback-tick<br/>playback-anchor · preview-frame<br/>preview-surface-state · export-done<br/>playback-ended"]:::ok
  end

  %% =====================================================================
  %% L3 · SHELL RUNTIME
  %% =====================================================================
  subgraph L3["L3 · SHELL RUNTIME · apps/desktop · src-tauri"]
    SH_APP["app.rs · Tauri builder + startup watchdog"]:::ok
    SH_STATE["AppState · state core.rs<br/>Store · PlaybackEngine · Preview · Audio"]:::good
    SH_GATE["transport gate · no two clocks"]:::good
    SH_CLOCK["playback clock thread · 8 ms tick"]:::ok
    SH_PREROLL["preroll · 500 ms max wait"]:::ok
    SH_SCHED["FrameScheduler · AtomicU64<br/>newest wins · no queue"]:::good
    SH_SNAP["SnapshotCache · generation + revision<br/>stale-while-revalidate · 8 s budget"]:::good
    SH_RING["PreviewRing · 4-8 slots"]:::good
    SH_DELIVERY["delivery worker<br/>identity revalidate + deadline decide"]:::good
    SH_SIDECAR["presentation sidecar<br/>12 entries · 3 s TTL · 32 acks"]:::ok
    SH_SURFACE["preview surface · wgpu native presenter"]:::good
    SH_STREAM["FrameStream · 64 MiB soft · 256 MiB hard"]:::good
    SH_RWORK["render worker · runs at sequence FPS deadline"]:::ok
    SH_BAKE["preview_render · P-3 bake worker<br/>render → encode → validate → commit"]:::good
    SH_BAKE_READ["baked segment reader<br/>own ffmpeg child"]:::ok
    SH_SLOT["media slot lock"]:::ok
    SH_PROV["MediaProviderCache · decoder sessions"]:::ok
    SH_GOV["resource governor thread · 500 ms<br/>samples machine · acts on tier change"]:::good
    SH_TEL["resource telemetry · PDH + GlobalMemoryStatusEx<br/>opt-in ring"]:::ok
    SH_PROC["process lifecycle<br/>Windows job objects kill-on-close<br/>staging sweep on boot"]:::good
    PB_SCAN["BREAK · full scan every live frame<br/>collect_skipped walks all 2640 clips<br/>even when the frame cache hits"]:::bad
    PB_SNAPB["BREAK · project_to_state rebuilds<br/>all 2640 snapshot clips on a render edit<br/>about 72 ms in debug"]:::bad
    PB_TEL["LIMIT · telemetry ring holds 2048 samples<br/>500 ms each = about 17 minutes<br/>cannot cover a 4-hour run"]:::warn
    PB_BAKE["UNPROVEN · bake isolation means<br/>governor step-down cannot reach the bake<br/>concurrent bake + playback not tested"]:::gap
  end

  %% =====================================================================
  %% L4 · AUTHORITATIVE STATE
  %% =====================================================================
  subgraph L4["L4 · AUTHORITATIVE STATE · rust/engine"]
    ST_RUST["APP Store · parking_lot Mutex in AppState<br/>the single project writer on desktop"]:::good
    ST_PROJECT["Project model<br/>sequences · tracks · clips · media assets<br/>keyframes · history dates"]:::ok
    ST_HISTORY["History · undo authority"]:::ok
    ST_DELTA["compact path<br/>clip edits + param diffs"]:::good
    ST_SNAP["snapshot fallback<br/>whole Project JSON"]:::bad
    ST_BATCH["batch accumulator<br/>gesture collapsed into one undo"]:::ok
    ST_REV["revision · lineage_revision · epoch"]:::good
    ST_SLICES["changed_slices classifier<br/>over-approximated from command"]:::good
    ST_CMD["EditorCommand serde wire<br/>TS and Rust share the union"]:::ok
    ST_RED["CORE reducer reduce.rs<br/>validates then mutates"]:::ok
    ST_VALID["validate_publication_gate<br/>fail closed on load"]:::good
    ST_REC["FMT RecoverySession<br/>recovery journal"]:::ok
    ST_FILE["FMT project file<br/>serde_json envelope + migrations"]:::ok
    ST_VCS["VCS · SHA-256 content-addressed objects<br/>DAG · branch lines · three-way merge<br/>milestones · transaction journal"]:::good
    PB_HIST["BREAK · history snapshot fallback<br/>CAUSE · command has no compact inverse<br/>RESULT · whole Project cloned twice<br/>serialized to JSON and parsed back<br/>MEASURED 56.389 ms vs 4.345 ms dispatch<br/>history 866,240 B vs 2,494 B<br/>undo p50 79.745 ms vs 0.317 ms<br/>4-hour ops 96-152 ms · max 292.6 ms"]:::bad
    PB_DRIFT["BREAK · undo float drift<br/>CAUSE · JSON round trip without<br/>exact float fidelity<br/>RESULT · project not byte-identical"]:::crit
    PB_VCS["GAP · VCS disabled in the shell<br/>VCS_ENABLED = false at state core.rs:44<br/>34 registered VCS commands error out<br/>library complete · product not integrated"]:::gap
  end

  %% =====================================================================
  %% L5 · MEDIA IN
  %% =====================================================================
  subgraph L5["L5 · MEDIA INGESTION · file to asset to timeline"]
    MD_PICK["file dialog · rfd"]:::ok
    MD_PROBE["ffprobe + SHA-256<br/>probe_file · sha256_of_file"]:::ok
    MD_INGEST["APP asset_store ingest<br/>streaming copy + SHA-256 in one pass"]:::good
    MD_ASSET["content-addressed asset<br/>project-N assets hash16.ext"]:::good
    MD_LINKED["large video at least 2 GiB<br/>linked · no copy · no hash"]:::ok
    MD_PREP["PreparedMediaImport<br/>probe record + hash + storage mode"]:::ok
    MD_REGISTER["commit_import_as<br/>ADD_MEDIA_ASSET into Store"]:::ok
    MD_THUMB["media_thumb extract_thumbnail<br/>no production caller · dead"]:::warn
    MD_WAVE["waveform peaks<br/>bounded window decode on demand"]:::ok
    MD_AUDIO_EXTRACT["octavius_extract_audio<br/>ffmpeg to 48 kHz stereo WAV"]:::ok
    MD_DROP["commit_external_drop<br/>not called by editor UI"]:::warn
    PB_PANEL["BREAK · panel re-hashes and re-probes<br/>on every upload change<br/>full file SHA-256 + ffprobe again<br/>hash result is discarded<br/>RESULT · cost grows with library size<br/>NOT YET MEASURED"]:::bad
    PB_TWO["DUPLICATION · Project.uploads AND<br/>Project.media_assets hold the same media<br/>both persisted · different readers"]:::warn
    PB_META["DUPLICATION · metadata stored flat<br/>duration width height fps<br/>and again inside probe JSON"]:::warn
    PB_PERSIST["DUPLICATION · localStorage autosave<br/>acs_project_v1 AND native project file"]:::warn
    PB_UNDO["DUPLICATION · import dispatches are unbatched<br/>each can push a native undo entry"]:::warn
    PB_AUDIO_DEC["DUPLICATION · audio decoded by<br/>extraction · waveform · mixer"]:::warn
    PB_WAVE3["DUPLICATION · waveform cached<br/>in three layers · Rust · TS peaks · TS AudioData"]:::warn
    PB_PROBE_OVER["DATA ISSUE · extracted audio replaces<br/>its probe with extracted_from only"]:::warn
  end

  %% =====================================================================
  %% L6 · DECODE
  %% =====================================================================
  subgraph L6["L6 · DECODE · frame providers"]
    DC_WINDOW["WindowLimiter · admission at spawn time<br/>typed CAPACITY_EXHAUSTED instead of eviction"]:::good
    DC_ADAPT["adaptive_live_stream_limit<br/>resolution · threads · bit depth · pressure<br/>1-4 per provider"]:::good
    DC_GLOBAL["global_live_stream_ceiling<br/>Normal 16 · Elevated 8 · Critical 4"]:::bad
    DC_FFMPEG["ffmpeg.exe child process<br/>software decode"]:::ok
    DC_GST["GStreamer pipeline provider"]:::ok
    DC_THREADS["ffmpeg decode threads + reader thread<br/>+ pixel conversion"]:::warn
    DC_PIPE["raw RGBA pipe to Rust reader"]:::warn
    DC_PREFETCH["prefetch 8 frames per window"]:::ok
    DC_HWACCEL["hardware decode surface<br/>still downloaded to CPU RGBA"]:::warn
    DC_SEG["SegmentSequentialReader<br/>baked preview decode · own ffmpeg child"]:::ok
    PB_DEC["BREAK · aggregate ceiling ignores CPU<br/>CAUSE · one constant 16/8/4 for every machine<br/>each stream costs about 3 threads<br/>on a 4-core 8-thread i5<br/>MEASURED p95 decode<br/>1 stream 18.5 ms · 4 streams 64 ms<br/>8 streams 142 ms · 12 streams 3577 ms<br/>seek p50 297 ms → 2790 ms"]:::crit
    PB_HW["MEASURED · hardware decode = 0.21x<br/>CAUSE · frames must return to CPU RGBA"]:::measured
  end

  %% =====================================================================
  %% L7 · EVALUATE
  %% =====================================================================
  subgraph L7["L7 · EVALUATE · time to frame description"]
    EV_INDEX["revision-keyed interval index<br/>candidate superset · shared evaluator"]:::good
    EV_CLIP["clip_eval · selection · transform<br/>compositing · crop · typography · masks"]:::ok
    EV_EFFECT["effect_eval · enabled VideoPixel effects"]:::ok
    EV_KEY["keyframe_eval · sample_track"]:::ok
    EV_CURVES["ner_curves · easing authority<br/>segment_progress"]:::good
    EV_MASK["mask-intel · matte provider"]:::ok
    EV_TEXT["TextRenderIR → typography layout<br/>rustybuzz shaping → Skia raster"]:::ok
    EV_TRANS["transition_eval · after clips"]:::ok
    EV_TIME["rational frame math<br/>time_ms = frame × den × 1000 / num"]:::good
    PB_TEXT["BREAK · text rebuilt every frame<br/>every word re-shaped · new TextBlob<br/>glyphs redrawn · no shaped-run cache<br/>RESULT · moving a caption costs<br/>the same as re-laying it out"]:::bad
    PB_KEY["DUPLICATION · TS sampler + Rust sampler<br/>same semantics implemented twice<br/>easing shared through WASM"]:::warn
    PB_TRANS["DUPLICATION · transition overlap<br/>computed three times per frame"]:::warn
  end

  %% =====================================================================
  %% L8 · RENDER AND GPU
  %% =====================================================================
  subgraph L8["L8 · RENDER AND GPU · wgpu"]
    RG_BUILD["RenderGraph builder<br/>rebuilt EVERY frame"]:::warn
    RG_VALIDATE["graph validation"]:::ok
    RG_TOPO["topological sort per frame"]:::warn
    GPU_EXEC["wgpu executor · Rust<br/>execute_to_textures"]:::good
    GPU_PASS["passes · fullscreen · composite · blend<br/>WGSL shaders"]:::ok
    GPU_POOL["texture pool · pressure-tier budget"]:::good
    GPU_SHADER["ShaderCache"]:::ok
    GPU_SUBMIT["one command encoder · one submit per frame"]:::good
    GPU_FP16["RGBA16F linear premultiplied<br/>quality profile · no CPU fallback"]:::ok
    GPU_RGBA8["RGBA8 sRGB fast profile"]:::ok
    GPU_READBACK["readback ring · 4 slots<br/>map + poll wait · 10 s cap"]:::warn
    PB_GRAPH["SUSPECTED · graph rebuild per frame<br/>CAUSE · no topology cache<br/>validate + topo sort every frame<br/>COST NOT YET MEASURED"]:::warn
  end

  %% =====================================================================
  %% L9 · DELIVERY
  %% =====================================================================
  subgraph L9["L9 · DELIVERY · preview to screen"]
    DL_DEADLINE["deadline decide · present / drop / hold"]:::good
    DL_DROP["drop or hold keeps previous image"]:::good
    DL_PRESENT["native surface present<br/>GPU texture stays resident"]:::good
    DL_READBACK["canvas readback<br/>GPU to CPU"]:::bad
    DL_JS["Tauri channel to JS<br/>then WebGPU upload"]:::bad
    DL_ACK["ack / fetched accounting"]:::ok
    PB_CANVAS["BREAK · canvas round trip<br/>GPU → CPU → JS → GPU<br/>31.64 MiB per 4K frame<br/>about 949 MiB per second each way at 30 FPS<br/>illustrative · not measured on Octavius"]:::bad
    PB_PROOF["UNQUALIFIED · native preview<br/>PREVIEW_DEFAULT = NativeOnly<br/>PROOF_RECORDED = false"]:::gap
  end
  %% =====================================================================
  %% L10 · EXPORT
  %% =====================================================================
  subgraph L10["L10 · EXPORT · frame to file"]
    EX_CMD["octavius_export_start<br/>plus capabilities status cancel clear save"]:::ok
    EX_FREEZE["freeze Project clone<br/>revision captured"]:::warn
    EX_QUEUE["ExportManager · FIFO · one worker"]:::ok
    EX_PROJ1["project_to_state<br/>render projection"]:::ok
    EX_PROJ2["project_to_audio_snapshot<br/>audio + preflight projection<br/>transitions dropped"]:::warn
    EX_PRE["preflight · two validators<br/>structure + capabilities + backend analysis"]:::good
    EX_INIT["GPU pipeline init<br/>device + pipelines"]:::warn
    EX_LOOP["frame loop · sequential<br/>evaluate → render → readback → write"]:::bad
    EX_AUDIO["render_audio_streaming<br/>bounded windows"]:::good
    EX_MUX["ffmpeg muxer · stdin rawvideo rgba"]:::ok
    EX_YUV["ffmpeg swscale · RGB to YUV<br/>codec profile + color metadata"]:::ok
    EX_VALIDATE["validate output<br/>probe + decode one middle frame"]:::ok
    EX_PROMOTE["promote work file"]:::ok
    EX_SAVE["octavius_export_save<br/>copy to destination"]:::warn
    EX_DONE["octavius://export-done"]:::ok
    PB_SEQ["BREAK · strictly sequential export<br/>no overlap of decode · upload · GPU<br/>readback · encoder<br/>MEASURED 40.47 ms per 720p multilayer frame<br/>= 24.7 FPS · 30 FPS budget 33.33 ms<br/>media fetch 15.48 ms · upload 7.98 ms<br/>compose 8.86 ms · readback 5.71 ms<br/>other 5.65 ms · effects 3.17 ms<br/>grading 1.17 ms<br/>upload + readback = 13.69 ms = 33.8 percent"]:::crit
    PB_INIT["MEASURED · GPU init per export<br/>649-1535 ms"]:::measured
    PB_CANCEL["BREAK · cancel only at frame boundaries<br/>frame context token is not linked<br/>to the job token"]:::warn
    PB_COPY["INEFFICIENCY · work file copied again<br/>to the destination"]:::warn
    PB_SAVE["SUSPECTED · save assumes .mp4<br/>worker may write .mov .webm .mkv<br/>not confirmed"]:::gap
    PB_AUDIO_PRE["BREAK · audio pre-pass decodes<br/>each clip for peaks and loudness<br/>then streaming decodes it again"]:::bad
    PB_VALID_WIP["FIXED IN WIP · 1440p/4K validator<br/>was decoding with the 1920 px preview cap<br/>now sets exact output geometry<br/>not committed yet"]:::wip
    PB_ROLL_WIP["FIXED IN WIP · roll-edit clamp panic<br/>checked clamp returns Err on empty range<br/>not committed yet"]:::wip
  end

  %% =====================================================================
  %% L11 · AUDIO
  %% =====================================================================
  subgraph L11["L11 · AUDIO · live and export"]
    AU_IPC["octavius_audio_* and audio_session_*<br/>36 commands"]:::ok
    AU_SESSION["PB AudioSession<br/>render worker + PcmRing"]:::good
    AU_PREP["prepare_dry_clip<br/>decode → rubato resample to 48 kHz<br/>trim → rate → stereo → rack → volume pan fades"]:::ok
    AU_CACHE["AudioClipReuseCache<br/>process-global · whole clips"]:::warn
    AU_MIX["128-frame block mix<br/>additive"]:::ok
    AU_RACK["live rack pass<br/>live-safe clips only"]:::warn
    AU_LIMITER["MasterTruePeakLimiter<br/>ceiling tracks master volume"]:::good
    AU_RATE["windowed-sinc rate conversion<br/>live only · after limiter"]:::warn
    AU_RING["PcmRing · lock-free"]:::good
    AU_CPAL["cpal device callback"]:::good
    AU_EXPORT_STREAM["render_audio_streaming<br/>production export"]:::good
    AU_EXPORT_REF["render_audio<br/>whole timeline buffered · legacy"]:::warn
    AU_LAB["Audio Lab · octavius-audio-lab-core"]:::ok
    AU_DSP["soundcraft-dsp chain<br>only used by Audio Lab"]:::ok
    PB_RACK["DUPLICATION · live rack processes<br/>the same clip twice · offline + streaming"]:::warn
    PB_WINDOW["INEFFICIENCY · window boundary<br/>re-decodes 250 ms on each side"]:::warn
    PB_PCM["INEFFICIENCY · decoded PCM cloned<br/>on cache hit and again in render"]:::warn
    PB_MIX2["DUPLICATION · two full mixers<br/>render_audio + render_audio_streaming<br/>parity is test-locked"]:::warn
    PB_SINK["LEGACY · PreviewAudioSink still locked<br/>by transport while the session runs"]:::warn
  end

  %% =====================================================================
  %% L12 · CACHES AND RESOURCES
  %% =====================================================================
  subgraph L12["L12 · CACHES AND RESOURCES · the OAMR runtime"]
    CA_PRESSURE["PROTO resource_pressure<br/>ONE authority · Normal / Elevated / Critical"]:::good
    CA_ACCOUNT["subsystem accounting<br/>per-subsystem byte counters"]:::good
    CA_POOL["GPU texture pool"]:::good
    CA_AUDIO_WIN["audio export window"]:::good
    CA_RENDER_CACHE["renderer frame cache budget"]:::good
    CA_FRAME["FrameCache · 60 frames · 128 MiB"]:::good
    CA_SNAP["SnapshotCache · generation + revision"]:::good
    CA_FAST["FastPathCache"]:::ok
    CA_PREVIEW["PCACHE persistent segment store<br/>index authoritative · startup reconcile"]:::good
    CA_TABLE["ChunkStatusTable · immutable snapshot"]:::good
    CA_QUEUE["bake queue · one queue all producers"]:::good
    CA_MATTE["MatteCache"]:::wip
    CA_TEMP["TemporalFrameCache"]:::warn
    CA_DECAUD["DecodedAudioCache · 128 MB LRU"]:::warn
    CA_SHADER["ShaderCache"]:::ok
    CA_WAVE["WaveformCache envelope"]:::warn
    CA_CONTENT["ContentCache captions"]:::ok
    CA_TEL["telemetry ring · 2048 samples"]:::warn
    CA_RB_ACC["ReadbackRing accounting"]:::warn
    PB_MATTE_WIP["FIXED IN WIP · MatteCache budget<br/>64 MiB · pressure tiers half and quarter<br/>LRU eviction · admission gate<br/>not committed yet"]:::wip
    PB_TEMP["INEFFICIENCY · TemporalFrameCache<br/>clones the full frame on a hit"]:::warn
    PB_DECAUD["INEFFICIENCY · DecodedAudioCache<br/>stores Arc but returns a deep clone"]:::warn
    PB_RBACC["ACCOUNTING GAP · ReadbackRing<br/>in-flight buffers not counted<br/>together with parked slots"]:::warn
  end

  %% =====================================================================
  %% L13 · EVIDENCE AND QUALIFICATION
  %% =====================================================================
  subgraph L13["L13 · EVIDENCE AND QUALIFICATION"]
    T_EXEC["EXECUTED TESTS · 2184 unit tests passed<br/>0 production-code failures confirmed<br/>3 ignored · 3 parallel audio failures<br/>they pass when serialized"]:::measured
    T_LIMIT["LIMITATION · 2.15 GiB free RAM at start<br/>full release workspace build could not run<br/>pre-built binaries were used<br/>live Tauri and WebView2 session not tested<br/>binary provenance at HEAD not established"]:::warn
    Q_FP16["UNPROVEN · 24.7 FPS was measured on Rgba8Fast<br/>the full FP16 quality path was not benchmarked"]:::gap
    Q_4H["UNQUALIFIED · 4-hour fixture structure verified<br/>2640 clips · 16 tracks · 1760 effects<br/>377 masks · 528 keyframes · 960 captions<br/>912 video 768 audio 15 transitions<br/>playback and export NOT qualified<br/>16 media references are unbound"]:::measured
    Q_LONG["HYGIENE · 619 source files over 400 lines<br/>max audio_session.rs 11467 lines"]:::warn
    Q_CYCLE["HYGIENE · 12 TS import cycle groups"]:::warn
    Q_LOG["HYGIENE · 991 console.log in production TS"]:::warn
  end

  %% =====================================================================
  %% L14 · LEGEND
  %% =====================================================================
  subgraph L14["L14 · HOW TO READ THIS MAP"]
    LG_OK["WORKS AS DESIGNED"]:::good
    LG_NOTE["NEUTRAL COMPONENT"]:::ok
    LG_PROB["CONFIRMED PROBLEM"]:::bad
    LG_CRIT["CRITICAL · correctness or P0"]:::crit
    LG_MEAS["MEASURED NUMBER"]:::measured
    LG_WARN["CAUSE OR CONSEQUENCE"]:::warn
    LG_GAP["UNPROVEN OR GAP"]:::gap
    LG_WIP["FIXED IN WORKING TREE · NOT COMMITTED"]:::wip
  end

  %% =====================================================================
  %% L1C · UI CONTROL SURFACE
  %% =====================================================================
  subgraph L1C["L1C · UI CONTROL SURFACE · verified from source"]
    UIC_MENUBAR["menu bar · Premiere-style<br/>File · Edit · Clip · Sequence<br/>Markers · Graphics and Titles<br/>View · Window · Help"]:::ok
    UIC_DIALOGS["dialogs · Preferences<br/>Project Settings · Sequence Settings<br/>Keyboard Shortcuts"]:::ok
    UIC_TOOLS["8 editing tools<br/>select · trackSelect · rippleEdit · razor<br/>pen · rectangle · hand · text<br/>shortcuts V A B C P R H T"]:::ok
    UIC_CONTEXT["context menus<br/>clip · timeline · mask · effect<br/>project panel · monitor view"]:::ok
    UIC_PANELS["panels<br/>project · source · program · timeline<br/>effect controls · text · keyframes<br/>curves · audio · export · browser"]:::ok
    UIC_ROUTE["interaction routing<br/>handler → EditorCommand → dispatch facade"]:::ok
  end

  %% =====================================================================
  %% L4C · PROJECT SCHEMAS
  %% =====================================================================
  subgraph L4C["L4C · PROJECT SCHEMAS · octavius-core model.rs · 38 top-level types"]
    SCH_PROJECT["Project"]:::ok
    SCH_SEQ["Sequence · CanvasSize · PixelAspect"]:::ok
    SCH_TRACK["Track · TrackType · TrackGroup · AudioTrackFormat"]:::ok
    SCH_CLIP["Clip · ClipType · Transform · TimeRange"]:::ok
    SCH_EFFECT["AppliedEffect"]:::ok
    SCH_TRANS["Transition · placement · alignment · easing · handles"]:::ok
    SCH_MARKER["TimelineMarker · SourceMarker · MarkerColor"]:::ok
    SCH_MEDIA["MediaAsset · UploadedFile · MediaProxy<br/>StoredMediaProbeV1 · AssetProvenance"]:::ok
    SCH_FONT["FontData · GlobalGradingState"]:::ok
    SCH_UI["UiState · ActiveTool · selection · playhead"]:::ok
  end

  %% =====================================================================
  %% L10B · AI · CAPTIONS · CLIPPING · BROWSER
  %% =====================================================================
  subgraph L10B["L10B · AI · CAPTIONS · CLIPPING · BROWSER"]
    AI_GATEWAY["shell AI gateway<br/>config · discover · generate · stream<br/>http · probe · stream sink · stats"]:::ok
    AI_PROVIDERS["providers · credentials · security · trace"]:::ok
    AI_SDK["frontend ai SDK + openai-compatible<br/>declared dependency"]:::ok
    CAP_PIPE["CAP octavius-captions<br/>decode · quality · chunks · transcribe<br/>language · refine · validate · merge<br/>alignment · power words"]:::ok
    CLIP_PIPE["octavius-clipping · 24 source files<br/>candidates · features · ranking · story<br/>composer · render · segment · timebase"]:::ok
    BROWSER["embedded Chromium host<br/>CDP · perception · research<br/>38 browser commands"]:::ok
    MASK_AI["MASK mask-intel segmentation<br/>MediaPipe tasks-vision declared"]:::ok
  end

  %% =====================================================================
  %% L12B · CONCURRENCY INVENTORY
  %% =====================================================================
  subgraph L12B["L12B · CONCURRENCY AND EXECUTION · static mention counts"]
    CON_THREADS["75 thread spawn sites"]:::measured
    CON_TOKIO["15 tokio spawn sites"]:::measured
    CON_MUTEX["387 Mutex mentions"]:::measured
    CON_RWLOCK["10 RwLock mentions"]:::measured
    CON_MPSC["70 mpsc channels"]:::measured
    CON_ONESHOT["3 oneshot channels"]:::measured
    CON_CONDVAR["57 Condvar mentions"]:::measured
    CON_ATOMIC64["606 AtomicU64 mentions"]:::measured
    CON_ATOMICBOOL["392 AtomicBool mentions"]:::measured
    CON_CANCEL["89 CancellationToken mentions"]:::measured
    CON_NOTE["counts are static source mentions<br/>across shell · export · playback<br/>not runtime instances"]:::warn
  end

  %% =====================================================================
  %% L15 · TECHNOLOGY MAP
  %% =====================================================================
  subgraph L15["L15 · TECHNOLOGY MAP · verified integrations"]
    TECH_FE["Next 16 · React 19 · TypeScript 5<br/>Zustand · Radix · Tailwind 4"]:::ok
    TECH_TAURI["Tauri 2 Rust shell"]:::ok
    TECH_WGPU["wgpu 0.19 · WGSL shaders"]:::ok
    TECH_FFMPEG["ffmpeg / ffprobe subprocess"]:::ok
    TECH_GST["GStreamer 0.25"]:::ok
    TECH_SKIA["Skia raster"]:::ok
    TECH_BZ["rustybuzz 0.20 · ttf-parser · ab_glyph"]:::ok
    TECH_CPAL["cpal 0.16 · vendored fork"]:::ok
    TECH_SYMPH["Symphonia 0.5"]:::ok
    TECH_RUBATO["rubato 0.14"]:::ok
    TECH_TOKIO["tokio · full features"]:::ok
    TECH_SERDE["serde · serde_json"]:::ok
    TECH_LOCK["parking_lot 0.12"]:::ok
    TECH_WIN["Windows APIs · job objects · PDH"]:::ok
    TECH_DECLARED["declared but usage unverified<br/>Remotion · pg · kysely · socket.io<br/>MediaPipe tasks-vision · Google GenAI"]:::gap
  end

  %% =====================================================================
  %% L16 · OAMR REGISTRY
  %% =====================================================================
  subgraph L16["L16 · OAMR RESOURCE REGISTRY"]
    OAMR_AUTH["resource_pressure authority"]:::good
    OAMR_ACCT["SubsystemAccounting per resource"]:::good
    OAMR_GOV["governor · 500 ms observation"]:::good
    OAMR_ADMIT["admission · request_memory_admission"]:::good
    OAMR_TIERS["tiers · Normal / Elevated / Critical"]:::good
    OAMR_CONSUMERS["consumers · decoder windows<br/>GPU pool · audio window · renderer cache<br/>matte cache"]:::good
    OAMR_RECLAIM["reclamation on tier change<br/>at most every 4 s"]:::good
  end

  %% =====================================================================
  %% FLOW · L0 REQUIREMENTS
  %% =====================================================================
  V_POS --> V_PREC
  V_POS --> V_QUAL
  V_POS --> V_PERF
  V_POS --> V_REL
  V_PERF --> PB_DEC
  V_PERF --> PB_SEQ
  V_PERF --> PB_HIST
  V_QUAL --> Q_FP16
  V_REL --> Q_4H
  V_PREC --> PB_DRIFT

  %% =====================================================================
  %% FLOW · L1 FRONTEND
  %% =====================================================================
  P_IMPORT --> UI_PANEL
  P_TIMELINE --> UI_TIMELINE
  P_MONITOR --> UI_CANVAS
  P_INSPECT --> UI_KF
  P_TEXT --> UI_CAPTION
  P_AUDIO --> AU_IPC
  P_EXPORT --> UI_EXPORT
  P_PROJECT --> EX_SAVE
  UI_APP --> UI_EDITOR
  UI_EDITOR --> UI_FACADE
  UI_TIMELINE --> UI_CMDS
  UI_KF --> UI_CMDS
  UI_CMDS --> UI_FACADE
  UI_FACADE --> UI_REDUCER
  UI_REDUCER --> UI_TSSTORE
  UI_TSSTORE --> UI_EDITOR
  UI_FACADE --> IPC_INVOKE
  UI_PANEL --> IPC_INVOKE
  UI_EXPORT --> IPC_INVOKE
  IPC_EVENTS --> UI_EVENTS
  UI_EVENTS --> UI_REV
  UI_REV --> UI_TSSTORE
  IPC_CHANNEL --> UI_CANVAS
  UI_CANVAS --> DL_ACK

  %% =====================================================================
  %% FLOW · L2 IPC
  %% =====================================================================
  IPC_INVOKE --> SH_APP
  SH_APP --> IPC_REG
  IPC_REG --> SH_STATE
  SH_APP --> SH_PROC

  %% =====================================================================
  %% FLOW · L3 SHELL
  %% =====================================================================
  SH_STATE --> ST_RUST
  SH_STATE --> SH_CLOCK
  SH_STATE --> SH_GATE
  SH_GATE --> SH_CLOCK
  SH_CLOCK --> SH_PREROLL
  SH_PREROLL --> SH_RING
  SH_CLOCK --> SH_SCHED
  SH_SCHED --> SH_RWORK
  SH_RWORK --> SH_SNAP
  SH_RWORK --> SH_RING
  SH_RING --> SH_DELIVERY
  SH_DELIVERY --> SH_SIDECAR
  SH_DELIVERY --> DL_DEADLINE
  SH_DELIVERY --> SH_STREAM
  SH_STREAM --> IPC_CHANNEL
  SH_RWORK --> PB_SCAN
  SH_RWORK --> PB_SNAPB
  SH_PROV --> DC_WINDOW
  SH_SLOT --> MD_INGEST
  SH_BAKE --> SH_BAKE_READ
  SH_BAKE_READ --> SH_RING
  SH_BAKE --> CA_PREVIEW
  SH_BAKE --> PB_BAKE
  SH_GOV --> CA_PRESSURE
  SH_GOV --> SH_TEL
  SH_TEL --> CA_TEL
  SH_PROC --> DC_FFMPEG
  SH_PROC --> MD_AUDIO_EXTRACT
  SH_SURFACE --> UI_CANVAS

  %% =====================================================================
  %% FLOW · L4 STATE
  %% =====================================================================
  ST_RUST --> ST_PROJECT
  ST_RUST --> ST_CMD
  ST_PROJECT --> ST_RED
  ST_CMD --> ST_RED
  ST_RED --> ST_REV
  ST_REV --> ST_SLICES
  ST_SLICES --> IPC_EVENTS
  ST_RUST --> ST_HISTORY
  ST_HISTORY --> ST_DELTA
  ST_HISTORY --> ST_SNAP
  ST_SNAP --> PB_HIST
  PB_HIST --> PB_DRIFT
  ST_RUST --> ST_BATCH
  ST_RUST --> ST_FILE
  ST_FILE --> ST_REC
  ST_FILE --> ST_VALID
  ST_VALID --> ST_RUST
  ST_RUST --> ST_VCS
  ST_VCS -.->|"disabled"| PB_VCS
  ST_PROJECT --> EV_CLIP
  ST_RUST --> EX_FREEZE
  EX_SAVE --> ST_FILE

  %% =====================================================================
  %% FLOW · L5 MEDIA
  %% =====================================================================
  MD_PICK --> MD_PROBE
  MD_PROBE --> MD_INGEST
  MD_INGEST --> MD_ASSET
  MD_ASSET --> MD_PREP
  MD_LINKED --> MD_PREP
  MD_PREP --> MD_REGISTER
  MD_REGISTER --> ST_RED
  MD_REGISTER --> MD_THUMB
  MD_REGISTER --> MD_WAVE
  MD_REGISTER --> MD_AUDIO_EXTRACT
  MD_AUDIO_EXTRACT --> MD_PREP
  MD_DROP --> ST_RED
  UI_PANEL --> PB_PANEL
  MD_REGISTER --> PB_TWO
  MD_REGISTER --> PB_META
  ST_FILE --> PB_PERSIST
  MD_REGISTER --> PB_UNDO
  MD_AUDIO_EXTRACT --> PB_AUDIO_DEC
  MD_AUDIO_EXTRACT --> PB_PROBE_OVER
  MD_WAVE --> PB_WAVE3
  MD_ASSET --> DC_FFMPEG
  MD_ASSET --> DC_SEG

  %% =====================================================================
  %% FLOW · L6 DECODE
  %% =====================================================================
  DC_WINDOW --> DC_ADAPT
  DC_ADAPT --> DC_GLOBAL
  DC_WINDOW --> DC_FFMPEG
  DC_WINDOW --> DC_GST
  DC_FFMPEG --> DC_THREADS
  DC_THREADS --> DC_PIPE
  DC_HWACCEL --> DC_PIPE
  DC_FFMPEG --> DC_PREFETCH
  DC_GLOBAL --> PB_DEC
  DC_THREADS --> PB_DEC
  DC_HWACCEL --> PB_HW

  %% =====================================================================
  %% FLOW · L7 EVALUATE
  %% =====================================================================
  SH_SNAP --> EV_INDEX
  EV_INDEX --> EV_CLIP
  EV_CLIP --> EV_EFFECT
  EV_CLIP --> EV_TEXT
  EV_CLIP --> EV_MASK
  EV_CLIP --> EV_TRANS
  EV_CLIP --> EV_TIME
  EV_EFFECT --> EV_KEY
  EV_KEY --> EV_CURVES
  EV_TEXT --> PB_TEXT
  EV_KEY --> PB_KEY
  EV_TRANS --> PB_TRANS
  EV_CLIP --> RG_BUILD

  %% =====================================================================
  %% FLOW · L8 RENDER
  %% =====================================================================
  RG_BUILD --> RG_VALIDATE
  RG_VALIDATE --> RG_TOPO
  RG_TOPO --> GPU_EXEC
  GPU_EXEC --> GPU_PASS
  GPU_EXEC --> GPU_POOL
  GPU_EXEC --> GPU_SHADER
  GPU_EXEC --> GPU_SUBMIT
  GPU_PASS --> GPU_FP16
  GPU_PASS --> GPU_RGBA8
  GPU_PASS --> GPU_READBACK
  RG_BUILD --> PB_GRAPH
  GPU_POOL --> CA_POOL

  %% =====================================================================
  %% FLOW · L9 DELIVERY
  %% =====================================================================
  DL_DEADLINE --> DL_DROP
  DL_DEADLINE --> DL_PRESENT
  DL_DEADLINE --> DL_READBACK
  DL_PRESENT --> SH_SURFACE
  DL_READBACK --> DL_JS
  DL_JS --> IPC_CHANNEL
  DL_JS --> UI_CANVAS
  UI_CANVAS --> DL_ACK
  DL_ACK --> SH_STREAM
  DL_DEADLINE --> PB_CANVAS
  DL_PRESENT --> PB_PROOF

  %% =====================================================================
  %% FLOW · L10 EXPORT
  %% =====================================================================
  UI_EXPORT --> EX_CMD
  EX_CMD --> EX_FREEZE
  EX_FREEZE --> EX_QUEUE
  EX_QUEUE --> EX_PROJ1
  EX_QUEUE --> EX_PROJ2
  EX_PROJ1 --> EX_PRE
  EX_PROJ2 --> EX_PRE
  EX_PRE --> EX_INIT
  EX_INIT --> EX_LOOP
  EX_LOOP --> EV_INDEX
  EX_LOOP --> EX_MUX
  EX_AUDIO --> EX_MUX
  EX_MUX --> EX_YUV
  EX_YUV --> EX_VALIDATE
  EX_VALIDATE --> EX_PROMOTE
  EX_PROMOTE --> EX_SAVE
  EX_SAVE --> EX_DONE
  EX_LOOP --> PB_SEQ
  EX_INIT --> PB_INIT
  EX_LOOP --> PB_CANCEL
  EX_MUX --> PB_COPY
  EX_MUX --> PB_SAVE
  EX_AUDIO --> PB_AUDIO_PRE
  EX_VALIDATE --> PB_VALID_WIP
  EX_LOOP --> PB_ROLL_WIP
  GPU_READBACK --> EX_MUX
  GPU_RGBA8 --> EX_MUX

  %% =====================================================================
  %% FLOW · L11 AUDIO
  %% =====================================================================
  AU_IPC --> AU_SESSION
  AU_SESSION --> AU_PREP
  AU_PREP --> AU_CACHE
  AU_CACHE --> AU_MIX
  AU_MIX --> AU_RACK
  AU_RACK --> AU_LIMITER
  AU_LIMITER --> AU_RATE
  AU_RATE --> AU_RING
  AU_RING --> AU_CPAL
  AU_MIX --> PB_RACK
  AU_PREP --> PB_WINDOW
  AU_CACHE --> PB_PCM
  AU_EXPORT_STREAM --> PB_MIX2
  AU_EXPORT_REF --> PB_MIX2
  AU_SESSION --> PB_SINK
  AU_LAB --> AU_DSP

  %% =====================================================================
  %% FLOW · L12 RESOURCES
  %% =====================================================================
  CA_PRESSURE --> CA_POOL
  CA_PRESSURE --> CA_AUDIO_WIN
  CA_PRESSURE --> CA_RENDER_CACHE
  CA_PRESSURE --> DC_GLOBAL
  CA_PRESSURE --> CA_MATTE
  CA_ACCOUNT --> CA_PRESSURE
  CA_MATTE --> PB_MATTE_WIP
  CA_MATTE --> EV_MASK
  CA_TEMP --> PB_TEMP
  CA_DECAUD --> AU_CACHE
  CA_DECAUD --> PB_DECAUD
  CA_RB_ACC --> GPU_READBACK
  CA_RB_ACC --> PB_RBACC
  CA_TEL --> PB_TEL
  CA_FRAME --> SH_RWORK
  CA_SNAP --> SH_SNAP
  CA_TABLE --> SH_BAKE_READ
  CA_QUEUE --> SH_BAKE
  CA_PREVIEW --> SH_BAKE
  CA_WAVE --> MD_WAVE
  CA_CONTENT --> EV_TEXT
  CA_SHADER --> GPU_SHADER
  CA_FAST --> SH_RWORK

  %% =====================================================================
  %% FLOW · L13 EVIDENCE
  %% =====================================================================
  T_EXEC -.->|"evidence for"| PB_DEC
  T_EXEC -.->|"evidence for"| PB_HIST
  T_EXEC -.->|"evidence for"| PB_SEQ
  T_EXEC -.->|"evidence for"| PB_VALID_WIP
  T_EXEC --> T_LIMIT
  T_LIMIT --> Q_FP16
  PB_SEQ --> Q_FP16
  Q_4H --> T_LIMIT
  Q_CYCLE -.-> UI_TSSTORE
  Q_LONG -.-> ST_RED
  Q_LOG -.-> UI_EDITOR

  %% =====================================================================
  %% FLOW · L1C UI CONTROL SURFACE
  %% =====================================================================
  UIC_MENUBAR --> UIC_ROUTE
  UIC_DIALOGS --> UIC_ROUTE
  UIC_TOOLS --> UIC_ROUTE
  UIC_CONTEXT --> UIC_ROUTE
  UIC_PANELS --> UIC_ROUTE
  UIC_ROUTE --> UI_CMDS

  %% =====================================================================
  %% FLOW · L4C SCHEMAS
  %% =====================================================================
  SCH_PROJECT --> ST_PROJECT
  SCH_SEQ --> ST_PROJECT
  SCH_TRACK --> ST_PROJECT
  SCH_CLIP --> ST_PROJECT
  SCH_EFFECT --> ST_PROJECT
  SCH_TRANS --> ST_PROJECT
  SCH_MARKER --> ST_PROJECT
  SCH_MEDIA --> ST_PROJECT
  SCH_FONT --> ST_PROJECT
  SCH_UI --> ST_PROJECT
  SCH_PROJECT --> ST_FILE
  SCH_MEDIA --> MD_PREP

  %% =====================================================================
  %% FLOW · L10B AI CAPTIONS CLIPPING BROWSER
  %% =====================================================================
  AI_GATEWAY --> AI_PROVIDERS
  AI_SDK -.-> AI_GATEWAY
  P_TEXT --> CAP_PIPE
  CAP_PIPE --> EV_TEXT
  CLIP_PIPE --> MD_DROP
  BROWSER --> IPC_REG
  MASK_AI --> EV_MASK

  %% =====================================================================
  %% FLOW · L12B CONCURRENCY
  %% =====================================================================
  CON_THREADS --> SH_STATE
  CON_TOKIO --> EX_LOOP
  CON_MUTEX --> ST_RUST
  CON_RWLOCK --> CA_PREVIEW
  CON_MPSC --> SH_STREAM
  CON_ONESHOT --> SH_DELIVERY
  CON_CONDVAR --> AU_RING
  CON_ATOMIC64 --> SH_SCHED
  CON_ATOMICBOOL --> SH_GATE
  CON_CANCEL --> PB_CANCEL
  CON_NOTE -.-> CON_THREADS

  %% =====================================================================
  %% FLOW · L15 TECHNOLOGIES
  %% =====================================================================
  TECH_FE --> UI_APP
  TECH_TAURI --> SH_APP
  TECH_WGPU --> GPU_EXEC
  TECH_FFMPEG --> DC_FFMPEG
  TECH_FFMPEG --> EX_MUX
  TECH_GST --> DC_GST
  TECH_SKIA --> EV_TEXT
  TECH_BZ --> EV_TEXT
  TECH_CPAL --> AU_CPAL
  TECH_SYMPH --> AU_PREP
  TECH_RUBATO --> AU_PREP
  TECH_RUBATO --> EX_AUDIO
  TECH_TOKIO --> EX_LOOP
  TECH_SERDE --> ST_CMD
  TECH_LOCK --> ST_RUST
  TECH_WIN --> SH_PROC
  TECH_WIN --> SH_TEL
  TECH_DECLARED -.-> UI_EXPORT

  %% =====================================================================
  %% FLOW · L16 OAMR
  %% =====================================================================
  OAMR_AUTH --> CA_PRESSURE
  OAMR_GOV --> SH_GOV
  OAMR_ACCT --> CA_ACCOUNT
  OAMR_ADMIT --> CA_PRESSURE
  OAMR_TIERS --> CA_PRESSURE
  OAMR_CONSUMERS --> CA_MATTE
  OAMR_RECLAIM --> SH_GOV
```
```
