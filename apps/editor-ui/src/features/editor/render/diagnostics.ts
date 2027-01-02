/**
 * render/diagnostics.ts
 * ─────────────────────────────────────────────────────────────
 * Core diagnostic instrumentation module for preview playback
 * degradation investigation.
 *
 * Provides an observability layer with three verbosity levels
 * (BASIC, VERBOSE, FULL) that captures runtime evidence at the
 * moment the preview turns black, identifying the first failing
 * subsystem rather than downstream symptoms.
 *
 * Usage:
 *   import { diagnostics, DiagLevel, setDiagLevel } from "./diagnostics";
 *   diagnostics.emit("renderer-change", { from: "live", to: "cached" });
 *   diagnostics.snapshot("playhead-drift");
 *   diagnostics.exportReport();
 */

// ─────────────────────────────────────────────────────────────
// DIAGNOSTIC LEVEL
// ─────────────────────────────────────────────────────────────

export enum DiagLevel {
  OFF = 0,
  BASIC = 1,
  VERBOSE = 2,
  FULL = 3,
}

let currentLevel: DiagLevel = DiagLevel.BASIC;
// Throttle long-task console output to 1/s so the UI thread is not flooded
// per-task; aggregated reports remain available via the ring buffer and
// the per-second flushLongTaskWindow() console line.
let _lastLongTaskConsole: number = 0;

export function getDiagLevel(): DiagLevel {
  return currentLevel;
}

export function setDiagLevel(level: DiagLevel): void {
  currentLevel = level;
  diagnostics.emit("level-change", { level });
}

// Parse URL param ?diag=FULL
if (typeof window !== "undefined") {
  const params = new URLSearchParams(window.location.search);
  const diagParam = params.get("diag");
  if (diagParam) {
    const map: Record<string, DiagLevel> = {
      OFF: DiagLevel.OFF,
      BASIC: DiagLevel.BASIC,
      VERBOSE: DiagLevel.VERBOSE,
      FULL: DiagLevel.FULL,
    };
    const parsed = map[diagParam.toUpperCase()];
    if (parsed !== undefined) {
      currentLevel = parsed;
    }
  }
}

// ─────────────────────────────────────────────────────────────
// TYPES
// ─────────────────────────────────────────────────────────────

// ─────────────────────────────────────────────────────────────
// TYPES
// ─────────────────────────────────────────────────────────────

import { marksOverlapping, mergePerfSection } from "./perf-probe";
import { perfModeEnabled, recordSuppressed } from "../utils/perf-mode";

export interface DiagEvent {
  t: number;
  type: string;
  msg: string;
  data?: unknown;
  ctx: {
    segmentId: string | null;
    clipId: string | null;
    track: string | null;
    hasTransition: boolean;
    effectCount: number;
    rendererPath: string;
  };
}

export interface FailureSnapshot {
  reason: string;
  timestamp: number;
  duration: number;
  memory: {
    jsHeapUsed: number;
    jsHeapTotal: number;
    jsHeapLimit: number;
    canvasCount: number;
    videoCount: number;
    audioCount: number;
  };
  renderQueue: {
    pending: number;
    running: number;
    completed: number;
    failed: number;
    avgLatency: number;
    avgExecutionTime: number;
    p95Latency: number;
    oldestPendingAge: number;
    throughput: number;
    jobs: Array<{
      id: string;
      priority: string;
      status: string;
      enqueueTime: number;
      startTime: number | null;
      finishTime: number | null;
      latency: number | null;
      executionTime: number | null;
    }>;
  };
  gpuResources: {
    textures: ResourceCounters;
    framebuffers: ResourceCounters;
    programs: ResourceCounters;
    buffers: ResourceCounters;
    vaos: ResourceCounters;
    shaders: ResourceCounters;
  };
  webglContexts: Record<string, { lost: boolean; error: number }>;
  drawCalls: DrawCallStats | null;
  videoState: VideoMetrics | null;
  rafLoops: Record<string, LoopMetrics>;
  rvfc: RvfcMetrics | null;
  playhead: {
    engineMs: number;
    videoMs: number;
    deltaMs: number;
    driftStatus: string;
  };
  segmentCache: {
    status: string;
    entryId: string | null;
    urlPresent: boolean;
    currentSegment: [number, number] | null;
    nextSegmentReady: boolean;
  };
  renderer: {
    path: string;
    showCachedLayer: boolean;
    rendererChangeReason: string;
  };
  longTasks: LongTaskMetrics;
  engineState: EngineStateSnapshot;
  phaseTiming: PhaseTimingSnapshot | null;
}

export interface AggregatedQueueStats {
  pending: number;
  running: number;
  completed: number;
  failed: number;
  avgLatency: number;
  avgExecutionTime: number;
  p95Latency: number;
  oldestPendingAge: number;
  throughput: number;
}

export interface ResourceCounters {
  created: number;
  deleted: number;
  alive: number;
}

export interface DrawCallStats {
  drawArrays: number;
  drawElements: number;
  fboBinds: number;
  textureBinds: number;
  viewportChanges: number;
  programSwitches: number;
}

export interface VideoMetrics {
  currentTime: number;
  readyState: number;
  networkState: number;
  paused: boolean;
  ended: boolean;
  playbackRate: number;
  droppedFrames: number;
  corruptedFrames: number;
  totalFrames: number;
  bufferedEnd: number;
  seekableEnd: number;
  error: string | null;
  timestamp: number;
}

export interface RvfcMetrics {
  active: boolean;
  lastCallbackTime: number;
  callbackRate: number;
  processingDuration: number;
  mediaTime: number;
  presentedFrames: number;
  expectedDisplayTime: number;
}

export interface LoopMetrics {
  name: string;
  active: boolean;
  lastInvokeTime: number;
  frames: number[];
  p50: number;
  p95: number;
  max: number;
  worstSpike: number;
  totalFrames: number;
  missedFrames: number;
}

export interface LongTaskMetrics {
  count: number;
  totalMs: number;
  worstMs: number;
  tasks: Array<{ duration: number; startTime: number }>;
}

export interface EngineStateSnapshot {
  playheadTime: number;
  isPlaying: boolean;
  playbackRate: number;
  rendererPath: string;
  showCachedLayer: boolean;
  timelineScale: number;
  zoomLevel: number;
  currentSequence: string;
  frameNumber: number;
  selectedClipId: string | null;
  activeTrackIds: string[];
}

export interface PhaseTimingSnapshot {
  cacheLookup: { p50: number; p95: number; max: number };
  playheadDispatch: { p50: number; p95: number; max: number };
  boundaryCheck: { p50: number; p95: number; max: number };
  videoSeek: { p50: number; p95: number; max: number };
}

export interface DiagnosticsReport {
  sessionId: string;
  level: DiagLevel;
  duration: number;
  timeline: DiagEvent[];
  snapshot: FailureSnapshot | null;
  summary: {
    totalFrames: number;
    droppedFrames: number;
    rafStarvationEvents: number;
    cacheMisses: number;
    rendererChanges: number;
    peakHeap: number;
    longTasks: number;
    longTaskTotalMs: number;
  };
}

// ─────────────────────────────────────────────────────────────
// SESSION
// ─────────────────────────────────────────────────────────────

const sessionId = crypto.randomUUID().slice(0, 8);
const sessionStart = performance.now();

// ─────────────────────────────────────────────────────────────
// CIRCULAR BUFFER (200 events)
// ─────────────────────────────────────────────────────────────

const MAX_EVENTS = 200;
const eventTimeline: DiagEvent[] = [];
let eventIndex = 0;

// ─────────────────────────────────────────────────────────────
// SUBSCRIBERS
// ─────────────────────────────────────────────────────────────

type DiagListener = (event: DiagEvent) => void;
const listeners = new Set<DiagListener>();

export function onDiagEvent(listener: DiagListener): () => void {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

// ─────────────────────────────────────────────────────────────
// CONTEXT STATE (mutable from outside)
// ─────────────────────────────────────────────────────────────

let currentContext: DiagEvent["ctx"] = {
  segmentId: null,
  clipId: null,
  track: null,
  hasTransition: false,
  effectCount: 0,
  rendererPath: "live",
};

export function setDiagContext(ctx: Partial<DiagEvent["ctx"]>): void {
  Object.assign(currentContext, ctx);
}

export function getDiagContext(): DiagEvent["ctx"] {
  return { ...currentContext };
}

// ─────────────────────────────────────────────────────────────
// SUMMARY COUNTERS
// ─────────────────────────────────────────────────────────────

const summary = {
  totalFrames: 0,
  droppedFrames: 0,
  rafStarvationEvents: 0,
  cacheMisses: 0,
  rendererChanges: 0,
  peakHeap: 0,
  longTasks: 0,
  longTaskTotalMs: 0,
};

export function incrementSummary(key: keyof typeof summary, value = 1): void {
  (summary as any)[key] += value;
}

export function setPeakHeap(bytes: number): void {
  if (bytes > summary.peakHeap) summary.peakHeap = bytes;
}

// ─────────────────────────────────────────────────────────────
// FAILURE SNAPSHOT (once per session)
// ─────────────────────────────────────────────────────────────

let snapshotCaptured = false;
let failureSnapshot: FailureSnapshot | null = null;
let postFailureTimer: ReturnType<typeof setInterval> | null = null;

// ─────────────────────────────────────────────────────────────
// SNAPSHOT DATA REGISTRIES (populated by sub-monitors)
// ─────────────────────────────────────────────────────────────

export interface SnapshotData {
  memory: FailureSnapshot["memory"];
  renderQueue: FailureSnapshot["renderQueue"];
  gpuResources: FailureSnapshot["gpuResources"];
  webglContexts: FailureSnapshot["webglContexts"];
  drawCalls: FailureSnapshot["drawCalls"];
  videoState: FailureSnapshot["videoState"];
  rafLoops: FailureSnapshot["rafLoops"];
  rvfc: FailureSnapshot["rvfc"];
  playhead: FailureSnapshot["playhead"];
  segmentCache: FailureSnapshot["segmentCache"];
  renderer: FailureSnapshot["renderer"];
  longTasks: FailureSnapshot["longTasks"];
  engineState: FailureSnapshot["engineState"];
  phaseTiming: FailureSnapshot["phaseTiming"];
}

const snapshotData: SnapshotData = {
  memory: { jsHeapUsed: 0, jsHeapTotal: 0, jsHeapLimit: 0, canvasCount: 0, videoCount: 0, audioCount: 0 },
  renderQueue: { pending: 0, running: 0, completed: 0, failed: 0, avgLatency: 0, avgExecutionTime: 0, p95Latency: 0, oldestPendingAge: 0, throughput: 0, jobs: [] },
  gpuResources: {
    textures: { created: 0, deleted: 0, alive: 0 },
    framebuffers: { created: 0, deleted: 0, alive: 0 },
    programs: { created: 0, deleted: 0, alive: 0 },
    buffers: { created: 0, deleted: 0, alive: 0 },
    vaos: { created: 0, deleted: 0, alive: 0 },
    shaders: { created: 0, deleted: 0, alive: 0 },
  },
  webglContexts: {},
  drawCalls: null,
  videoState: null,
  rafLoops: {},
  rvfc: null,
  playhead: { engineMs: 0, videoMs: 0, deltaMs: 0, driftStatus: "NORMAL" },
  segmentCache: { status: "red", entryId: null, urlPresent: false, currentSegment: null, nextSegmentReady: false },
  renderer: { path: "live", showCachedLayer: false, rendererChangeReason: "none" },
  longTasks: { count: 0, totalMs: 0, worstMs: 0, tasks: [] },
  engineState: { playheadTime: 0, isPlaying: false, playbackRate: 1, rendererPath: "live", showCachedLayer: false, timelineScale: 1, zoomLevel: 1, currentSequence: "", frameNumber: 0, selectedClipId: null, activeTrackIds: [] },
  phaseTiming: null,
};

export function updateSnapshotData(partial: Partial<SnapshotData>): void {
  Object.assign(snapshotData, partial);
}

// ─────────────────────────────────────────────────────────────
// CORE API
// ─────────────────────────────────────────────────────────────

function emit(type: string, data?: unknown): void {
  if (currentLevel === DiagLevel.OFF) return;

  const t = performance.now() - sessionStart;
  const msg = typeof data === "object" && data !== null && "msg" in data
    ? String((data as any).msg)
    : "";

  const event: DiagEvent = {
    t,
    type,
    msg,
    data,
    ctx: { ...currentContext },
  };

  // Append to circular buffer
  if (eventTimeline.length < MAX_EVENTS) {
    eventTimeline.push(event);
  } else {
    eventTimeline[eventIndex % MAX_EVENTS] = event;
  }
  eventIndex++;

  // Console output gated by level; long-task events are aggregated per-second
  // via flushLongTaskWindow() — do not emit per-task console lines to avoid
  // UI-thread flood. The ring buffer and perf-probe aggregation remain active.
  if (currentLevel >= DiagLevel.BASIC) {
    const ctxStr = event.ctx.segmentId ? ` seg=${event.ctx.segmentId}` : "";
    const prefix = `[${sessionId}] ${(t / 1000).toFixed(3)}s`;
    const dataStr = data ? ` ${JSON.stringify(data).slice(0, 200)}` : "";
    if (type !== "long-task") {
      if (type === "snapshot-suppressed" || type === "failure" || type === "session-start" || type.includes("STARVATION") || type.includes("DRIFT") || type.includes("ERROR") || type.includes("LOST")) {
        console.warn(`${prefix} ${type}${ctxStr}${dataStr}`);
      } else if (perfModeEnabled()) {
        // The dev build forwards every console line to the dev server on the
        // WebView2 UI thread that must acknowledge the shared-buffer post, so
        // a diagnostic flood becomes the stutter it is meant to diagnose. The
        // performance mode keeps the line in a bounded ring and off the
        // console.
        //
        // ERROR-class lines still print (the branch above): a failed frame
        // must never be silent.
        recordSuppressed(`${prefix} ${type}${ctxStr}${dataStr}`);
      } else {
        console.log(`${prefix} ${type}${ctxStr}${dataStr}`);
      }
    }
    // long-task aggregated output is handled in flushLongTaskWindow()
  }

  // Notify subscribers
  Array.from(listeners).forEach((l) => {
    try { l(event); } catch { /* swallow */ }
  });
}

function snapshot(reason: string): void {
  if (snapshotCaptured) {
    emit("snapshot-suppressed", { reason });
    return;
  }
  snapshotCaptured = true;

  const duration = performance.now() - sessionStart;
  const snap: FailureSnapshot = {
    reason,
    timestamp: performance.now(),
    duration,
    ...snapshotData,
  };
  failureSnapshot = snap;

  emit("failure", { reason, duration });

  // Console dump
  console.warn(
    `\n========== FAILURE SNAPSHOT ==========\n` +
    `Session: ${sessionId} | Level: ${DiagLevel[currentLevel]} | Duration: ${(duration / 1000).toFixed(3)}s\n` +
    `Reason: ${reason}\n` +
    `Timeline: ${eventTimeline.length} events\n` +
    `Segment: ${snap.segmentCache.entryId ?? "none"} | Track: ${snap.playhead.driftStatus}\n` +
    `--------------------------------------\n` +
    `MEMORY\n` +
    `  JS Heap: ${(snap.memory.jsHeapUsed / 1024 / 1024).toFixed(1)}MB / ${(snap.memory.jsHeapTotal / 1024 / 1024).toFixed(1)}MB\n` +
    `  Canvas: ${snap.memory.canvasCount} | Video: ${snap.memory.videoCount} | Audio: ${snap.memory.audioCount}\n` +
    `--------------------------------------\n` +
    `RENDER QUEUE\n` +
    `  Pending: ${snap.renderQueue.pending}, Running: ${snap.renderQueue.running}, Done: ${snap.renderQueue.completed}, Failed: ${snap.renderQueue.failed}\n` +
    `--------------------------------------\n` +
    `RAF LOOPS\n` +
    Object.entries(snap.rafLoops).map(([k, v]) =>
      `  ${k}: active=${v.active} p50=${v.p50.toFixed(1)}ms p95=${v.p95.toFixed(1)}ms max=${v.max.toFixed(1)}ms missed=${v.missedFrames}/${v.totalFrames}`
    ).join("\n") +
    `\n--------------------------------------\n` +
    `VIDEO STATE\n` +
    (snap.videoState ? `  currentTime: ${snap.videoState.currentTime}\n  readyState: ${snap.videoState.readyState}\n  dropped: ${snap.videoState.droppedFrames}` : "  N/A") +
    `\n=====================================\n`
  );

  // Start post-failure logging (10s at 1s intervals)
  postFailureTimer = setInterval(() => {
    emit("post-failure", { heap: snapshotData.memory.jsHeapUsed });
  }, 1000);

  setTimeout(() => {
    if (postFailureTimer) {
      clearInterval(postFailureTimer);
      postFailureTimer = null;
    }
    exportReport();
  }, 10_000);
}

function getTimeline(): DiagEvent[] {
  if (eventTimeline.length < MAX_EVENTS) return [...eventTimeline];
  // Return in reverse chronological order (most recent first)
  const result: DiagEvent[] = [];
  for (let i = 0; i < MAX_EVENTS; i++) {
    result.push(eventTimeline[(eventIndex - 1 - i + MAX_EVENTS * 2) % MAX_EVENTS]);
  }
  return result;
}

function exportReport(): void {
  const report: DiagnosticsReport = {
    sessionId,
    level: currentLevel,
    duration: performance.now() - sessionStart,
    timeline: getTimeline(),
    snapshot: failureSnapshot,
    summary: { ...summary },
  };

  const blob = new Blob([JSON.stringify(report, null, 2)], { type: "application/json" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = `diagnostics-${sessionId}.json`;
  a.click();
  URL.revokeObjectURL(url);

  emit("report-exported", { sessionId });
}

function getSessionId(): string {
  return sessionId;
}

// ─────────────────────────────────────────────────────────────
// LONG TASK MONITORING (PerformanceObserver)
// ─────────────────────────────────────────────────────────────

/**
 * How far before a long task's `startTime` the attribution window reaches back.
 *
 * A task's startTime is when the browser began the task, which can be slightly
 * BEFORE the mark that opened the work (the mark is written on entry into the
 * instrumented span, and a task boundary is a browser concept). Without the
 * pad, the span that caused the block is the one most likely to be missed.
 */
const LONG_TASK_MARK_PAD_MS = 250;

/** Rolling 1-second window published to the perf probe. */
const _longTaskWindow = {
  count: 0,
  totalMs: 0,
  worstMs: 0,
  worstMarks: [] as { name: string; duration: number }[],
  windowStart: performance.now(),
};

function flushLongTaskWindow(): void {
  const now = performance.now();
  if (now - _longTaskWindow.windowStart < 1000) return;
  _longTaskWindow.windowStart = now;
  if (_longTaskWindow.count === 0) return;
  const count = _longTaskWindow.count;
  const totalMs = _longTaskWindow.totalMs;
  const worstMs = _longTaskWindow.worstMs;
  const worstMarks = _longTaskWindow.worstMarks;
  mergePerfSection("long-tasks", {
    windowMs: 1000,
    count,
    totalMs: Math.round(totalMs * 100) / 100,
    worstMs: Math.round(worstMs * 100) / 100,
    worstMarks,
  });
  // Consolidated console output: one line per second, replacing per-task logs.
  const worstMarkNames = worstMarks.map((m) => m.name).join(", ");
  const aggregateLine = `[${sessionId}] long-tasks: count=${count} totalMs=${totalMs.toFixed(
    1,
  )}ms worstMs=${worstMs.toFixed(1)}ms worstMarks=${worstMarkNames || "none"}`;
  if (perfModeEnabled()) {
    // Even one line per second is forwarded to the dev server on the UI
    // thread that must acknowledge the shared-buffer post. The line is kept
    // in the bounded ring instead.
    recordSuppressed(aggregateLine);
  } else {
    console.log(aggregateLine);
  }
  _longTaskWindow.count = 0;
  _longTaskWindow.totalMs = 0;
  _longTaskWindow.worstMs = 0;
  _longTaskWindow.worstMarks = [];
}

/**
 * Accumulate one observed long task into the rolling 1-second window and
 * flush it when the window is due.
 *
 * Extracted so the Long Tasks observer and the tests drive the SAME
 * aggregation: the window arithmetic and the summary line are the production
 * path, not a test-only re-implementation.
 */
export function noteLongTask(
  duration: number,
  marks: { name: string; duration: number }[],
): void {
  _longTaskWindow.count++;
  _longTaskWindow.totalMs += duration;
  if (duration > _longTaskWindow.worstMs) {
    _longTaskWindow.worstMs = duration;
    _longTaskWindow.worstMarks = marks.map((m) => ({
      name: m.name,
      duration: m.duration,
    }));
  }
  flushLongTaskWindow();
}

/** Test-only: force the 1-second long-task aggregate window to flush. */
export function __flushLongTaskWindowForTests(): void {
  // Pretend the window started a second ago, so the flush is due.
  _longTaskWindow.windowStart = performance.now() - 1001;
  flushLongTaskWindow();
}

/** Test-only: clear the long-task window so one test cannot leak into the next. */
export function __resetLongTaskWindowForTests(): void {
  _longTaskWindow.count = 0;
  _longTaskWindow.totalMs = 0;
  _longTaskWindow.worstMs = 0;
  _longTaskWindow.worstMarks = [];
  _longTaskWindow.windowStart = performance.now();
}

function initLongTaskObserver(): void {
  if (typeof PerformanceObserver === "undefined") return;

  try {
    const observer = new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) {
        const duration = entry.duration;
        const startTime = entry.startTime;

        summary.longTasks++;
        summary.longTaskTotalMs += duration;

        snapshotData.longTasks.count = summary.longTasks;
        snapshotData.longTasks.totalMs = summary.longTaskTotalMs;
        if (duration > snapshotData.longTasks.worstMs) {
          snapshotData.longTasks.worstMs = duration;
        }
        snapshotData.longTasks.tasks.push({ duration, startTime });
        // Keep only last 20 tasks
        if (snapshotData.longTasks.tasks.length > 20) {
          snapshotData.longTasks.tasks.shift();
        }

        // Phase 0 attribution: the Long Tasks API reports a duration but cannot
        // name the JS that produced it. The perf probe remembers the spans it
        // bracketed (store dispatches, shared-buffer uploads, native clock
        // ticks), so the heaviest overlapping span is reported with the task.
        // This is what turns "156ms long task" into "SET_PLAYHEAD → KeyframePanel".
        const marks = marksOverlapping(
          startTime - LONG_TASK_MARK_PAD_MS,
          startTime + duration,
        );
        // The rolling 1-second window: ONE console line per second replaces
        // one line per task. The per-task evidence still reaches the ring
        // buffer and every subscriber below.
        noteLongTask(duration, marks);

        emit("long-task", {
          duration,
          startTime,
          name: entry.name,
          count: summary.longTasks,
          // Empty when the probe is disarmed: the event shape is additive, so
          // existing consumers keep working unchanged.
          marks: marks.map((m) => m.name),
          worstMark: marks[0]?.name ?? null,
        });
      }
    });
    observer.observe({ type: "longtask", buffered: true });
  } catch {
    // longtask not supported
  }
}

// ─────────────────────────────────────────────────────────────
// GC PAUSE DETECTION
// ─────────────────────────────────────────────────────────────

let lastHeapSample = 0;
let lastHeapSampleTime = 0;

function checkGcPause(): void {
  const memory = (performance as any).memory;
  if (!memory) return;

  const used = memory.usedJSHeapSize;
  const now = performance.now();

  if (lastHeapSampleTime > 0) {
    const delta = lastHeapSample - used;
    const timeDelta = now - lastHeapSampleTime;

    if (delta > 50 * 1024 * 1024 && timeDelta < 100) {
      emit("gc-pause", {
        heapBefore: (lastHeapSample / 1024 / 1024).toFixed(1),
        heapAfter: (used / 1024 / 1024).toFixed(1),
        delta: (-delta / 1024 / 1024).toFixed(1),
        timeDelta: timeDelta.toFixed(1),
      });
    }
  }

  lastHeapSample = used;
  lastHeapSampleTime = now;

  snapshotData.memory.jsHeapUsed = used;
  snapshotData.memory.jsHeapTotal = memory.totalJSHeapSize;
  snapshotData.memory.jsHeapLimit = memory.jsHeapSizeLimit;
  setPeakHeap(used);
}

// ─────────────────────────────────────────────────────────────
// MEMORY PRESSURE MONITORING
// ─────────────────────────────────────────────────────────────

let memoryInterval: ReturnType<typeof setInterval> | null = null;

function startMemoryMonitoring(): void {
  if (memoryInterval) return;

  // Check heap every 2s at VERBOSE+
  memoryInterval = setInterval(() => {
    if (currentLevel < DiagLevel.VERBOSE) return;
    checkGcPause();

    const memory = (performance as any).memory;
    if (memory) {
      emit("heap", {
        used: (memory.usedJSHeapSize / 1024 / 1024).toFixed(1),
        total: (memory.totalJSHeapSize / 1024 / 1024).toFixed(1),
        limit: (memory.jsHeapSizeLimit / 1024 / 1024).toFixed(1),
      });
    }

    // Canvas context count every 5s
    if (typeof document !== "undefined") {
      snapshotData.memory.canvasCount = document.querySelectorAll("canvas").length;
      snapshotData.memory.videoCount = document.querySelectorAll("video").length;
      snapshotData.memory.audioCount = document.querySelectorAll("audio").length;

      emit("contexts", {
        canvasCount: snapshotData.memory.canvasCount,
        videoCount: snapshotData.memory.videoCount,
        audioCount: snapshotData.memory.audioCount,
      });
    }
  }, 2000);
}

// ─────────────────────────────────────────────────────────────
// INITIALIZATION
// ─────────────────────────────────────────────────────────────

let initialized = false;

export function initDiagnostics(): void {
  if (initialized) return;
  initialized = true;

  emit("session-start", {
    level: DiagLevel[currentLevel],
    userAgent: typeof navigator !== "undefined" ? navigator.userAgent.slice(0, 60) : "unknown",
  });

  // Log Performance profile guidance on first load
  if (typeof console !== "undefined") {
    console.warn(
      "\n" +
      "=== DIAGNOSTIC INSTRUMENTATION ACTIVE ===\n" +
      `Session: ${sessionId} | Level: ${DiagLevel[currentLevel]}\n\n` +
      "To capture a Chrome Performance profile:\n" +
      "  1. Open DevTools → Performance tab\n" +
      "  2. Check 'Screenshots' and 'Memory'\n" +
      "  3. Click Record\n" +
      "  4. Reproduce the issue (play until preview degrades)\n" +
      "  5. Stop recording → Save .cpuprofile\n\n" +
      "Compare Profile A (no render, baseline) vs Profile B (after render, failure)\n" +
      "Focus on: Self time, Call count, Top 10 hottest functions\n" +
      "==========================================\n"
    );
  }

  initLongTaskObserver();
  startMemoryMonitoring();

  // Live sub-monitor (lazy import to avoid circular deps)
  import("./raf-monitor").then((m) => m.rafMonitor.startMonitoring()).catch(() => {});
}

// Auto-init on import (browser only)
if (typeof window !== "undefined" && typeof document !== "undefined") {
  // Defer to next tick so consumers can set level first
  queueMicrotask(() => initDiagnostics());
}

// ─────────────────────────────────────────────────────────────
// EXPORTED OBJECT
// ─────────────────────────────────────────────────────────────

export const diagnostics = {
  emit,
  snapshot,
  getTimeline,
  exportReport,
  getSessionId,
  updateSnapshotData,
  setDiagContext,
  incrementSummary,
  setPeakHeap,
};
