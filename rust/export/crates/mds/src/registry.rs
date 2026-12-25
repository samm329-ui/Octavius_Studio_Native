//! Definitive subsystem registry and media capability registry.
//!
//! Subsystem IDs are the 44 architecture regions from
//! `docs/master-system-reconstruction-2026-12-24/data/system-model.json`.
//! Coverage statuses reflect ACTUAL MDS measurement points implemented in this
//! checkout; a region being named in the registry is not a claim of complete
//! coverage. Blind spots are explicit.

use serde::{Deserialize, Serialize};

use crate::schema::Subsystem;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CoverageStatus {
    Implemented,
    Partial,
    Missing,
    NotMeasurable,
    NotApplicable,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubsystemRegistryEntry {
    pub id: String,
    pub label: String,
    pub layer: u8,
    pub source_modules: Vec<String>,
    pub entry_points: Vec<String>,
    pub measurement_points: Vec<String>,
    pub measurement_type: String,
    pub collection_method: String,
    pub event_frequency: String,
    pub sampling_policy: String,
    pub data_emitted: Vec<String>,
    pub blind_spots: Vec<String>,
    pub coverage_status: CoverageStatus,
    pub implementation_notes: String,
}

struct Seed {
    id: &'static str,
    layer: u8,
    label: &'static str,
    modules: &'static [&'static str],
    entries: &'static [&'static str],
    points: &'static [&'static str],
    mtype: &'static str,
    method: &'static str,
    freq: &'static str,
    policy: &'static str,
    data: &'static [&'static str],
    blind: &'static [&'static str],
    status: CoverageStatus,
}

const SEEDS: &[Seed] = &[
    Seed { id: "ui-shell", layer: 0, label: "Application shell: menus, toolbar, dialogs, shortcuts", modules: &["apps/editor-ui/src/features/editor/editor.tsx", "apps/editor-ui/src/features/editor/menu-bar.tsx"], entries: &["EditorShell boot", "menu/toolbar handlers"], points: &["global user-interaction listeners", "preset chain event", "error/unhandledrejection capture"], mtype: "event + trace", method: "TS MDS client batched to octavius_mds_record_events", freq: "interaction-driven", policy: "all profiles (user_interaction kept in baseline)", data: &["interaction kind", "preset identity", "trace_id"], blind: &["individual menu item handler durations not yet wrapped", "React commit duration only via opt-in hook"], status: CoverageStatus::Partial },
    Seed { id: "ui-panels", layer: 0, label: "Panels and inspectors", modules: &["apps/editor-ui/src/features/editor/panels/"], entries: &["preset-gallery-panel", "effect controls"], points: &["preset selection chain (withMdsOperation)", "selective preset-card visual-state snapshot"], mtype: "event + counter", method: "TS MDS client", freq: "control-change", policy: "active/deep", data: &["preset id", "effective params hash", "render counts"], blind: &["most panel components not individually instrumented", "style recalculation not measured"], status: CoverageStatus::Partial },
    Seed { id: "ui-timeline", layer: 0, label: "Timeline and editing interactions", modules: &["apps/editor-ui/src/features/editor/timeline/"], entries: &["timeline pointer handlers", "dispatchEditorCommand"], points: &["dispatchEditorCommand command span", "timeline metrics (existing)"], mtype: "trace + event", method: "TS dispatch facade + existing octavius_timeline_metrics", freq: "command-driven", policy: "active/deep", data: &["command type", "duration", "revision"], blind: &["drag session sub-steps not individually timed"], status: CoverageStatus::Partial },
    Seed { id: "ui-player", layer: 0, label: "Program monitor and overlays", modules: &["apps/editor-ui/src/features/editor/player/"], entries: &["native-preview-driver", "webgpu-preview-canvas"], points: &["selective DOM/computed-style visual snapshot", "IPC delivery timing"], mtype: "snapshot + event", method: "mds-visual.ts on snapshot request", freq: "on-demand", policy: "snapshot + visual_state", data: &["geometry", "computed styles", "text metrics"], blind: &["continuous canvas frame capture not enabled (no GPU readbacks)"], status: CoverageStatus::Partial },
    Seed { id: "fe-state", layer: 1, label: "Frontend state: EngineStore, reducer, selectors, history", modules: &["apps/editor-ui/src/features/editor/engine/"], entries: &["engineStore.dispatch", "dispatchEditorCommand"], points: &["command dispatch event with before/after revision"], mtype: "event", method: "TS dispatch facade", freq: "command-driven", policy: "active/deep", data: &["command type", "revision", "duration"], blind: &["individual reducer cases not timed", "selector recomputation not counted"], status: CoverageStatus::Partial },
    Seed { id: "fe-bridge", layer: 1, label: "Native bridge: dispatch facade, invoke, events, revision mirror", modules: &["apps/editor-ui/src/features/editor/bridge/native-invoke.ts", "apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts", "mds-client.ts"], entries: &["invokeNative", "dispatchEditorCommand"], points: &["IPC round-trip timing", "payload size estimate", "timeout/error outcome", "trace context"], mtype: "trace + event", method: "TS wrapper + batched flush", freq: "per IPC call", policy: "active/deep", data: &["command name", "round-trip ms", "payload bytes", "outcome"], blind: &["serialization vs transfer split is not separable in WebView"], status: CoverageStatus::Implemented },
    Seed { id: "fe-ai", layer: 1, label: "Agent X frontend: runtime, tools, gateway client, UI", modules: &["apps/editor-ui/src/features/editor/ai/"], entries: &["ai-trace.ts", "usage-store"], points: &["existing AI trace + error capture"], mtype: "event", method: "existing ai-trace (not duplicated)", freq: "AI step", policy: "active/deep", data: &["step events if bridged"], blind: &["AI gateway spans not bridged into MDS session yet"], status: CoverageStatus::Partial },
    Seed { id: "ipc", layer: 2, label: "Tauri IPC surface: commands, events, channels", modules: &["apps/desktop/src-tauri/src/app.rs", "apps/desktop/src-tauri/src/commands/"], entries: &["octavius_dispatch", "invoke_handler"], points: &["octavius_dispatch command span", "frontend trace handoff (mds_trace_id/mds_parent_span_id)", "frontend invoke round-trip"], mtype: "trace", method: "Rust span + TS IPC event", freq: "per command", policy: "active/deep", data: &["wire type", "duration", "revision before/after", "outcome", "payload bytes"], blind: &["Tauri internal serialization cost not isolated", "non-dispatch commands only covered by frontend timing"], status: CoverageStatus::Implemented },
    Seed { id: "sh-runtime", layer: 3, label: "Tauri shell runtime: AppState, command domains, workers", modules: &["apps/desktop/src-tauri/src/state/", "apps/desktop/src-tauri/src/commands/"], entries: &["AppState", "command domains"], points: &["MDS session/commands", "dispatch span", "export/mask command spans", "ResourceProbe samples"], mtype: "trace + metric", method: "mds.rs + collector thread", freq: "command + adaptive sample", policy: "baseline/active/deep", data: &["resource samples", "activity state", "command outcomes"], blind: &["per-command spans not yet added to every domain"], status: CoverageStatus::Implemented },
    Seed { id: "sh-preview", layer: 3, label: "Native preview pipeline: clock, scheduler, ring, snapshot, render worker", modules: &["apps/desktop/src-tauri/src/preview_loop/", "apps/desktop/src-tauri/src/preview_pipeline/", "apps/desktop/src-tauri/src/preview_render/"], entries: &["publish_with_desired", "delivery_worker_main", "reader loop"], points: &["ring publish frame_stage", "reader queue entry/exit", "delivery take", "existing preview_perf/preview_diag"], mtype: "trace + frame_stage", method: "guarded mds hooks in existing paths", freq: "per frame (active/deep)", policy: "active/deep", data: &["frame_index", "generation", "revision", "desired", "queue wait"], blind: &["scheduler tick internals not instrumented", "render worker stage timings remain in preview_perf"], status: CoverageStatus::Partial },
    Seed { id: "sh-delivery", layer: 3, label: "Presentation and delivery: FrameStream, sidecar, monitor state, surface", modules: &["apps/desktop/src-tauri/src/frame_stream.rs", "apps/desktop/src-tauri/src/preview_loop/delivery.rs"], entries: &["send_rgba_inner", "note_ack_kind", "delivery_worker_main"], points: &["frame_stream send frame_stage", "presentation ack frame_stage", "delivery take"], mtype: "frame_stage", method: "guarded mds hooks", freq: "per frame (active/deep)", policy: "active/deep", data: &["sequence", "payload bytes", "inflight bytes", "ack outcome"], blind: &["OS-level swapchain presentation not directly observable"], status: CoverageStatus::Implemented },
    Seed { id: "sh-preview-cache", layer: 3, label: "Persistent preview artifact cache: bake and reader workers", modules: &["apps/desktop/src-tauri/src/preview_render/"], entries: &["bake job", "reader worker"], points: &["reader_decode/reader_publish/reader_decode_error frame_stage events", "frame_cache snapshot via probe"], mtype: "metric", method: "ResourceProbe", freq: "adaptive sample", policy: "baseline/active/deep", data: &["cache retained/budget when available"], blind: &["bake worker queue depth not yet emitted"], status: CoverageStatus::Partial },
    Seed { id: "sh-browser", layer: 3, label: "Embedded Chromium browser and CDP perception", modules: &["apps/desktop/src-tauri/src/browser/"], entries: &["browser commands"], points: &["error/lifecycle events via MDS"], mtype: "event", method: "MDS recorder", freq: "lifecycle", policy: "baseline/active", data: &["command errors if recorded"], blind: &["CDP latency not instrumented"], status: CoverageStatus::Partial },
    Seed { id: "sh-ai-gateway", layer: 3, label: "Rust AI gateway: providers, credentials, streaming", modules: &["apps/desktop/src-tauri/src/commands/ai_cmd.rs"], entries: &["AI commands"], points: &["command errors/lifecycle"], mtype: "event", method: "MDS recorder", freq: "request", policy: "active/deep", data: &["outcome"], blind: &["provider streaming latency not yet spanned"], status: CoverageStatus::Partial },
    Seed { id: "eng-core", layer: 4, label: "octavius-core: model, commands, reducer, history, registries", modules: &["rust/engine/crates/octavius-core/"], entries: &["EditorCommand", "Store dispatch"], points: &["octavius_dispatch span (shell boundary)", "revision before/after"], mtype: "trace", method: "shell dispatch span", freq: "per command", policy: "active/deep", data: &["revision delta", "command duration"], blind: &["reducer case internals not timed"], status: CoverageStatus::Partial },
    Seed { id: "eng-app", layer: 4, label: "octavius-app: Store, dispatch, persistence, media ops, interchange", modules: &["rust/engine/crates/octavius-app/"], entries: &["Store::dispatch", "replace_project"], points: &["dispatch span", "probe caches/resources"], mtype: "trace", method: "shell dispatch span", freq: "per command", policy: "active/deep", data: &["duration", "revision"], blind: &["history cloning cost not isolated"], status: CoverageStatus::Partial },
    Seed { id: "eng-format", layer: 4, label: "octavius-format: project file and recovery journal", modules: &["rust/engine/crates/octavius-format/"], entries: &["project serialization"], points: &["lifecycle/error events"], mtype: "event", method: "MDS recorder", freq: "save/load", policy: "baseline/active", data: &["save/reopen durations when wrapped"], blind: &["serialization timing not yet wrapped"], status: CoverageStatus::Partial },
    Seed { id: "eng-media", layer: 4, label: "octavius-media: asset registry and source resolution", modules: &["rust/engine/crates/octavius-media/"], entries: &["asset registry"], points: &["command spans + resource probe"], mtype: "trace + metric", method: "dispatch span + probe", freq: "command-driven", policy: "active/deep", data: &["duration"], blind: &["asset resolution cost not isolated"], status: CoverageStatus::Partial },
    Seed { id: "eng-preview-cache", layer: 4, label: "octavius-preview-cache: segment store, manifest, queue", modules: &["rust/engine/crates/octavius-preview-cache/"], entries: &["segment store"], points: &["cache stats via probe when exposed"], mtype: "metric", method: "ResourceProbe", freq: "adaptive sample", policy: "baseline/active/deep", data: &["retained bytes if exposed"], blind: &["segment store counters not yet wired"], status: CoverageStatus::Partial },
    Seed { id: "pb-engine", layer: 5, label: "octavius-playback: transport, frame cache, fast path, scene", modules: &["rust/engine/crates/octavius-playback/", "apps/desktop/src-tauri/src/playback_clock.rs"], entries: &["transport tick", "playback clock"], points: &["runtime work activity (playback lease)", "frame pipeline events"], mtype: "event + metric", method: "MDS activity + frame hooks", freq: "tick/frame", policy: "active/deep", data: &["playback active windows", "frame pacing via frames"], blind: &["per-tick transport cost not spanned"], status: CoverageStatus::Partial },
    Seed { id: "pb-audio", layer: 5, label: "Audio engine: AudioSession, PcmRing, mixer, racks, cpal", modules: &["rust/engine/crates/octavius-playback/src/audio_session.rs", "rust/export/crates/audio/"], entries: &["AudioSession", "mixer"], points: &["resource probe (audio session if exposed)"], mtype: "metric", method: "ResourceProbe", freq: "adaptive sample", policy: "baseline/active/deep", data: &["audio subsystem bytes"], blind: &["underruns/A-V drift not yet instrumented in MDS"], status: CoverageStatus::Partial },
    Seed { id: "me-decode", layer: 5, label: "Media decode: ner-decoder providers, ffmpeg, GStreamer", modules: &["rust/export/crates/decoder/"], entries: &["VideoProvider", "StreamingVideoProvider", "GStreamerVideoProvider"], points: &["existing preview_perf decoder counters", "frame pipeline reader events"], mtype: "metric + frame_stage", method: "ResourceProbe + reader hooks", freq: "adaptive sample / per frame", policy: "active/deep", data: &["decoder opens/closes/delivered counters", "frame stages"], blind: &["decode request vs queue wait not separated per frame yet"], status: CoverageStatus::Partial },
    Seed { id: "me-providers", layer: 5, label: "Shell media providers: cache, resolution, slots", modules: &["apps/desktop/src-tauri/src/media_providers/", "apps/desktop/src-tauri/src/media_slot_metrics.rs"], entries: &["slot metrics", "media providers"], points: &["existing slot/timeline metrics (reusable)", "dispatch spans"], mtype: "metric", method: "existing metrics + probe", freq: "on demand", policy: "active/deep", data: &["slot ops", "timeline stage metrics"], blind: &["not yet merged into MDS session events"], status: CoverageStatus::Partial },
    Seed { id: "me-ingest", layer: 5, label: "Media ingestion: probe, hash, asset store, thumbnails, waveforms", modules: &["rust/engine/crates/octavius-media/", "apps/desktop/src-tauri/src/commands/media.rs"], entries: &["import commands"], points: &["command spans", "existing preview_perf import sample"], mtype: "trace", method: "dispatch span", freq: "import", policy: "active/deep", data: &["import duration"], blind: &["hash/thumbnail sub-stages not isolated"], status: CoverageStatus::Partial },
    Seed { id: "ev-core", layer: 6, label: "Timeline evaluation: SceneIR, clip/effect/keyframe/transition eval", modules: &["rust/export/crates/evaluation/"], entries: &["EvaluationEngine"], points: &["existing preview_perf stage timings"], mtype: "metric", method: "ResourceProbe (preview_perf summary)", freq: "adaptive sample", policy: "active/deep", data: &["per-stage stats from preview_perf"], blind: &["per-clip evaluation not individually spanned"], status: CoverageStatus::Partial },
    Seed { id: "rd-cpu", layer: 6, label: "CPU renderer: text, grading, effects, transitions", modules: &["rust/export/crates/renderer/"], entries: &["RenderPipeline", "TimelineRenderer"], points: &["existing preview_perf stages", "ring publish frame_stage"], mtype: "metric + frame_stage", method: "ResourceProbe + ring hook", freq: "adaptive / per frame", policy: "active/deep", data: &["render stage timings"], blind: &["text layout/raster timing not individually spanned"], status: CoverageStatus::Partial },
    Seed { id: "gpu-exec", layer: 6, label: "GPU executor: wgpu device, passes, shaders, readback", modules: &["rust/export/crates/gpu/"], entries: &["GpuDevice", "RenderGraphExecutor"], points: &["GPU engine utilization + VRAM via resource probe", "texture format bytes via OAMR"], mtype: "metric", method: "ResourceProbe", freq: "adaptive sample", policy: "baseline/active/deep", data: &["gpu engine %", "dedicated/shared VRAM"], blind: &["submission count / texture lifetime events not yet emitted", "no added readbacks"], status: CoverageStatus::Partial },
    Seed { id: "rg-graph", layer: 6, label: "Render graph, canonical frames, color, curves, snapshot", modules: &["rust/export/crates/render-graph/", "rust/export/crates/color/"], entries: &["RenderGraph builder"], points: &["existing preview_perf + ring publish"], mtype: "metric", method: "ResourceProbe", freq: "adaptive", policy: "active/deep", data: &["stage timings"], blind: &["color-conversion precision events not yet instrumented"], status: CoverageStatus::Partial },
    Seed { id: "ex-runtime", layer: 7, label: "Export runtime: service, pipeline, providers, validation", modules: &["apps/desktop/src-tauri/src/commands/export.rs", "rust/export/crates/runtime/"], entries: &["octavius_export_start", "octavius_export_cancel"], points: &["export start/cancel spans + runtime work lease", "export job lifecycle events"], mtype: "trace + event", method: "MDS hooks in commands/export.rs", freq: "per export job", policy: "active/deep", data: &["job id", "outcome", "duration"], blind: &["per-frame encoder throughput not yet emitted"], status: CoverageStatus::Partial },
    Seed { id: "ex-audio", layer: 7, label: "Export audio: mixer, racks, loudness, analysis", modules: &["rust/export/crates/audio/"], entries: &["export audio mixer"], points: &["resource probe"], mtype: "metric", method: "ResourceProbe", freq: "adaptive sample", policy: "active/deep", data: &["audio bytes"], blind: &["mixer duration per job not yet spanned"], status: CoverageStatus::Partial },
    Seed { id: "ex-encode", layer: 7, label: "Encoding and muxing: encoder seam, ffmpeg muxer", modules: &["rust/export/crates/encoder/", "rust/export/crates/muxer/"], entries: &["Encoder", "StreamHandle::finish", "SequenceStreamHandle::finish"], points: &["export job span", "child process sampling (ffmpeg)"], mtype: "trace + metric", method: "MDS export hook + probe children", freq: "job + adaptive", policy: "active/deep", data: &["encode job duration", "ffmpeg child cpu/rss"], blind: &["per-frame encode throughput not yet emitted"], status: CoverageStatus::Partial },
    Seed { id: "ex-preflight", layer: 7, label: "Preflight and capability registries", modules: &["rust/export/crates/preflight/"], entries: &["preflight"], points: &["export command span"], mtype: "trace", method: "export hook", freq: "per export", policy: "active/deep", data: &["preflight duration"], blind: &["individual checks not timed"], status: CoverageStatus::Partial },
    Seed { id: "rs-oamr", layer: 8, label: "OAMR resource pressure authority", modules: &["rust/export/crates/protocol/src/resource_pressure.rs"], entries: &["aggregate_memory_snapshot", "global_resource_snapshot"], points: &["resource sample oamr totals + subsystem bytes + pressure tier + reclaims"], mtype: "metric", method: "ResourceProbe (direct protocol calls)", freq: "adaptive (2s/500ms/200ms)", policy: "baseline/active/deep", data: &["oamr_total_bytes", "subsystem bytes", "pressure tier/level", "reclaims", "admission rejections"], blind: &["allocation-site backtraces not captured"], status: CoverageStatus::Implemented },
    Seed { id: "rs-caches", layer: 8, label: "Caches and budgets: frame, matte, GPU pool, readback, audio", modules: &["rust/export/crates/mask-intel/src/cache.rs", "apps/desktop/src-tauri/src/preview_pipeline/"], entries: &["MatteCache", "PreviewRing", "FrameStream"], points: &["matte cache snapshot via probe", "ring publish records", "frame_stream inflight bytes"], mtype: "metric + event", method: "ResourceProbe + hooks", freq: "adaptive sample / per frame", policy: "active/deep", data: &["matte retained/budget/accounting", "ring publish log", "inflight bytes"], blind: &["frame/GPU pool/readback cache counters not all exposed"], status: CoverageStatus::Partial },
    Seed { id: "ai-captions", layer: 9, label: "Captions and transcription pipeline", modules: &["rust/engine/crates/octavius-captions/", "apps/desktop/src-tauri/src/commands/captions.rs"], entries: &["caption templates", "transcription"], points: &["preset chain event", "command spans"], mtype: "event + trace", method: "TS preset hook + dispatch span", freq: "control-change", policy: "active/deep", data: &["preset id", "target clips", "command duration"], blind: &["transcription provider timing not yet spanned"], status: CoverageStatus::Partial },
    Seed { id: "ai-clipping", layer: 9, label: "Clipping pipeline: candidates, ranking, stories, render", modules: &["rust/engine/crates/octavius-clipping/", "apps/desktop/src-tauri/src/commands/clipping.rs"], entries: &["clipping commands", "render_one"], points: &["command spans"], mtype: "trace", method: "dispatch span", freq: "command-driven", policy: "active/deep", data: &["duration", "outcome"], blind: &["render subprocess lifecycle already bounded but not spanned in MDS yet"], status: CoverageStatus::Partial },
    Seed { id: "ai-mask", layer: 9, label: "Mask intelligence: SAM2 segmentation, mattes, cache", modules: &["rust/export/crates/mask-intel/", "apps/desktop/src-tauri/src/commands/mask_intel.rs"], entries: &["octavius_mask_track_sequence", "octavius_mask_segment_frame"], points: &["mask command spans", "runtime work lease", "matte cache probe"], mtype: "trace + metric", method: "MDS hooks in commands/mask_intel.rs", freq: "per request", policy: "active/deep", data: &["duration", "cancelled/superseded outcome", "cache stats"], blind: &["inference pre/post-processing split not yet emitted"], status: CoverageStatus::Partial },
    Seed { id: "ai-rotoscope", layer: 9, label: "Rotoscope: MediaPipe browser worker and matte staging", modules: &["apps/editor-ui/src/features/editor/player/mask/", "apps/desktop/src-tauri/src/commands/mattes.rs"], entries: &["matte staging commands"], points: &["dispatch spans", "matte cache probe"], mtype: "trace", method: "dispatch span", freq: "staging", policy: "active/deep", data: &["duration"], blind: &["browser worker timing not instrumented"], status: CoverageStatus::Partial },
    Seed { id: "vcs", layer: 10, label: "Version control subsystem", modules: &["rust/engine/crates/octavius-vcs/", "apps/desktop/src-tauri/src/commands/vcs.rs"], entries: &["vcs commands"], points: &["dispatch spans"], mtype: "trace", method: "dispatch span", freq: "command-driven", policy: "active/deep", data: &["duration"], blind: &["individual vcs operations not spanned"], status: CoverageStatus::Partial },
    Seed { id: "persist", layer: 10, label: "Project persistence and recovery", modules: &["apps/desktop/src-tauri/src/commands/project.rs", "rust/engine/crates/octavius-format/"], entries: &["project save/load"], points: &["dispatch spans", "persistence runtime work activity"], mtype: "trace", method: "dispatch span", freq: "save/load", policy: "active/deep", data: &["duration", "outcome"], blind: &["serialized bytes not yet emitted per save"], status: CoverageStatus::Partial },
    Seed { id: "fs", layer: 10, label: "Filesystem, staging and external processes", modules: &["apps/desktop/src-tauri/src/commands/path_guard.rs", "rust/engine/crates/octavius-app/src/asset_store.rs"], entries: &["asset store", "staging"], points: &["resource probe children + session artifacts"], mtype: "metric", method: "ResourceProbe", freq: "adaptive sample", policy: "baseline/active/deep", data: &["child process cpu/rss", "session artifact bytes"], blind: &["per-file read/write latency not instrumented"], status: CoverageStatus::Partial },
    Seed { id: "tech-ext", layer: 11, label: "External technologies and subprocesses", modules: &["docs/master-system-reconstruction-2026-12-24/data/system-model.json"], entries: &["FFmpeg", "GStreamer", "WebView2", "ONNX Runtime"], points: &["child process sampling (existing resource_telemetry)", "system telemetry"], mtype: "metric", method: "ResourceProbe", freq: "adaptive sample", policy: "baseline/active/deep", data: &["child pid/name/rss/cpu", "gpu engines"], blind: &["GStreamer internal queues not observable without GStreamer tracing"], status: CoverageStatus::Partial },
    Seed { id: "build-tooling", layer: 11, label: "Build, packaging, CI and verification tooling", modules: &["tools/", "scripts/"], entries: &["dev server", "tsc", "cargo"], points: &["system telemetry children list (dev processes)"], mtype: "metric", method: "ResourceProbe", freq: "adaptive sample", policy: "baseline/active/deep", data: &["process list rss/cpu"], blind: &["compilation/reload events not yet captured in session timeline"], status: CoverageStatus::Partial },
    Seed { id: "connector", layer: 11, label: "FCP7 interchange connector", modules: &["connector/src/"], entries: &["interchange export"], points: &["command spans"], mtype: "trace", method: "dispatch span", freq: "command-driven", policy: "active/deep", data: &["duration"], blind: &["writer stages not isolated"], status: CoverageStatus::Partial },
];

/// Build the definitive subsystem registry (44 entries in architecture layer order).
pub fn subsystem_registry() -> Vec<SubsystemRegistryEntry> {
    let mut out: Vec<SubsystemRegistryEntry> = SEEDS
        .iter()
        .map(|s| SubsystemRegistryEntry {
            id: s.id.to_string(),
            label: s.label.to_string(),
            layer: s.layer,
            source_modules: s.modules.iter().map(|m| m.to_string()).collect(),
            entry_points: s.entries.iter().map(|m| m.to_string()).collect(),
            measurement_points: s.points.iter().map(|m| m.to_string()).collect(),
            measurement_type: s.mtype.to_string(),
            collection_method: s.method.to_string(),
            event_frequency: s.freq.to_string(),
            sampling_policy: s.policy.to_string(),
            data_emitted: s.data.iter().map(|m| m.to_string()).collect(),
            blind_spots: s.blind.iter().map(|m| m.to_string()).collect(),
            coverage_status: s.status,
            implementation_notes: "Coverage status reflects actual MDS measurement points in this checkout; named subsystems are not a claim of complete coverage.".to_string(),
        })
        .collect();
    // Defensive: ensure every architecture region has an entry even if a seed
    // is ever missed. Missing seeds are explicitly marked MISSING.
    for sub in Subsystem::ALL {
        if !out.iter().any(|e| e.id == sub.id()) {
            out.push(SubsystemRegistryEntry {
                id: sub.id().to_string(),
                label: sub.id().to_string(),
                layer: 0,
                source_modules: Vec::new(),
                entry_points: Vec::new(),
                measurement_points: Vec::new(),
                measurement_type: "none".to_string(),
                collection_method: "none".to_string(),
                event_frequency: "none".to_string(),
                sampling_policy: "none".to_string(),
                data_emitted: Vec::new(),
                blind_spots: vec!["no measurement point registered".to_string()],
                coverage_status: CoverageStatus::Missing,
                implementation_notes: "Region present in architecture model but not seeded.".to_string(),
            });
        }
    }
    out.sort_by_key(|e| (e.layer, e.id.clone()));
    out
}

/// Measurement coverage summary counts.
pub fn coverage_counts(entries: &[SubsystemRegistryEntry]) -> std::collections::BTreeMap<String, usize> {
    let mut map = std::collections::BTreeMap::new();
    for e in entries {
        let key = serde_json::to_value(e.coverage_status)
            .ok()
            .and_then(|v| v.as_str().map(|s| s.to_string()))
            .unwrap_or_else(|| "UNKNOWN".to_string());
        *map.entry(key).or_insert(0) += 1;
    }
    map
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CapabilityStatus {
    VerifiedEndToEnd,
    VerifiedPartial,
    DecodeOnly,
    PreviewUnsupported,
    ExportUnsupported,
    ConversionRequired,
    Failed,
    Unverified,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaCapabilityEntry {
    pub container: String,
    pub codec: String,
    pub profile: String,
    pub resolution: String,
    pub bit_depth: String,
    pub pixel_format: String,
    pub frame_rate: String,
    pub colour_space: String,
    pub decoder: String,
    pub decoder_output: String,
    pub preview_conversion: String,
    pub gpu_format: String,
    pub preview_result: String,
    pub export_result: String,
    pub precision: String,
    pub status: CapabilityStatus,
    pub notes: String,
}

/// Planned media capability matrix rows.
///
/// IMPORTANT: every row starts `UNVERIFIED`. Statuses are only promoted by an
/// actual end-to-end MDS media probe; source-level dependencies or enum
/// definitions never promote a row.
pub fn baseline_media_capability_registry() -> Vec<MediaCapabilityEntry> {
    let row = |container: &str,
               codec: &str,
               profile: &str,
               resolution: &str,
               bit_depth: &str,
               pixel_format: &str,
               frame_rate: &str,
               colour_space: &str| MediaCapabilityEntry {
        container: container.to_string(),
        codec: codec.to_string(),
        profile: profile.to_string(),
        resolution: resolution.to_string(),
        bit_depth: bit_depth.to_string(),
        pixel_format: pixel_format.to_string(),
        frame_rate: frame_rate.to_string(),
        colour_space: colour_space.to_string(),
        decoder: "unverified".to_string(),
        decoder_output: "unverified".to_string(),
        preview_conversion: "unverified".to_string(),
        gpu_format: "unverified".to_string(),
        preview_result: "unverified".to_string(),
        export_result: "unverified".to_string(),
        precision: "unverified".to_string(),
        status: CapabilityStatus::Unverified,
        notes: "Requires an actual MDS end-to-end media probe (decode → convert → preview → export).".to_string(),
    };
    vec![
        row("MP4", "H.264", "High", "1920x1080", "8-bit", "yuv420p", "CFR 30000/1001", "bt709 limited"),
        row("MP4", "H.264", "Main", "1280x720", "8-bit", "yuv420p", "CFR 30", "bt709 limited"),
        row("MP4", "HEVC", "Main10", "3840x2160", "10-bit", "yuv420p10le", "CFR 30", "bt2020 (HDR metadata unverified)"),
        row("MOV", "ProRes", "422 HQ", "1920x1080", "10-bit", "yuv422p10le", "CFR 25", "bt709"),
        row("MOV", "ProRes", "4444", "1920x1080", "12-bit", "yuv444p12le", "CFR 25", "bt709"),
        row("MKV", "VP9", "Profile 0", "1920x1080", "8-bit", "yuv420p", "VFR", "bt709"),
        row("WEBM", "VP8", "n/a", "1280x720", "8-bit", "yuv420p", "VFR", "bt709"),
        row("MP4", "AV1", "Main", "1920x1080", "10-bit", "yuv420p10le", "CFR 30", "bt2020"),
        row("WAV", "PCM", "s16le", "n/a", "16-bit", "pcm_s16le", "48kHz stereo", "n/a"),
        row("MP4", "AAC", "LC", "n/a", "16-bit", "aac", "48kHz stereo", "n/a"),
    ]
}

/// Render the media capability matrix markdown from registry rows.
pub fn media_capability_matrix_markdown(entries: &[MediaCapabilityEntry]) -> String {
    let mut out = String::new();
    out.push_str("| Container | Codec | Profile | Resolution | Bit depth | Pixel format | Frame rate | Colour space | Decoder | Decoder output | Preview conversion | GPU format | Preview result | Export result | Precision | Status |\n");
    out.push_str("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n");
    for e in entries {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            e.container, e.codec, e.profile, e.resolution, e.bit_depth, e.pixel_format,
            e.frame_rate, e.colour_space, e.decoder, e.decoder_output, e.preview_conversion,
            e.gpu_format, e.preview_result, e.export_result, e.precision,
            serde_json::to_value(e.status).ok().and_then(|v| v.as_str().map(|s| s.to_string())).unwrap_or_default()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_covers_all_44_regions_without_duplicates() {
        let reg = subsystem_registry();
        assert_eq!(reg.len(), 44);
        let mut ids: Vec<&str> = reg.iter().map(|e| e.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 44);
        for sub in Subsystem::ALL {
            assert!(reg.iter().any(|e| e.id == sub.id()), "missing {}", sub.id());
        }
        assert!(!reg.iter().any(|e| e.coverage_status == CoverageStatus::Missing));
        let counts = coverage_counts(&reg);
        assert!(counts.get("IMPLEMENTED").copied().unwrap_or(0) >= 1);
        assert!(counts.get("PARTIAL").copied().unwrap_or(0) >= 1);
    }

    #[test]
    fn media_capability_rows_start_unverified_and_render_markdown() {
        let rows = baseline_media_capability_registry();
        assert!(!rows.is_empty());
        assert!(rows.iter().all(|r| r.status == CapabilityStatus::Unverified));
        let md = media_capability_matrix_markdown(&rows);
        assert!(md.contains("| Container | Codec |"));
        assert!(md.contains("UNVERIFIED"));
    }
}
