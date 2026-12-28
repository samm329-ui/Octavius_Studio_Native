/**
 * export-workspace/use-export-workspace.ts — single controller for the page.
 *
 * Owns the canonical config, capability report, source facts, live job queue
 * and the real native frame request. Components receive this controller and
 * never keep a second copy of an export setting.
 */

"use client";

import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import {
  invokeNative,
  isNativeShell,
  listenNativeEvent,
} from "../bridge/native-event-bridge";
import {
  getRenderingProfile,
  subscribeAppPreferences,
} from "../settings/app-preferences";
import { coerceConfig, defaultConfig, type ExportConfiguration } from "../render/export/export-config";
import { emptyCapabilities, type ExportCapabilities } from "../render/export/export-capabilities";
import { applyPreset, presetById } from "../render/export/export-presets";
import {
  cancelExport,
  cancelExportPreview,
  nextExportPreviewRequestId,
  fetchCapabilities,
  fetchExportStatus,
  renderPreviewFrame,
  startArgsFromConfig,
  startExport,
  type ExportDoneWire,
  type ExportJobWire,
  type ExportProgressWire,
} from "./export-client";
import { readSourceMetadata, type SourceMetadata } from "./source-metadata";
import { loadSavedPresets, persistSavedPresets, type SavedPreset } from "./saved-presets";
import {
  dequeueJob,
  enqueueJob,
  mergeProgress,
  mergeStatus,
  type JobMeta,
  type QueuedJob,
} from "./job-tracking";

export type { SavedPreset } from "./saved-presets";
export type { JobMeta } from "./job-tracking";

interface PlaybackTick {
  playhead_ms?: number;
  playing?: boolean;
}

export interface WorkspaceController {
  config: ExportConfiguration;
  capabilities: ExportCapabilities | null;
  source: SourceMetadata;
  jobs: ExportJobWire[];
  queuedJobs: QueuedJob[];
  jobMeta: Record<string, JobMeta>;
  activePreset: string;
  savedPresets: SavedPreset[];
  native: boolean;
  busy: boolean;
  error: string | null;
  queueOpen: boolean;
  setQueueOpen: (open: boolean) => void;
  currentTimeMs: number;
  playing: boolean;
  preview: { dataUrl: string; width: number; height: number } | null;
  frameError: string | null;
  update: (patch: Partial<ExportConfiguration> | ((c: ExportConfiguration) => ExportConfiguration)) => void;
  choosePreset: (id: string) => void;
  chooseSavedPreset: (index: number) => void;
  savePreset: () => void;
  start: (kind: "export" | "queue") => Promise<void>;
  startQueued: (id: string) => Promise<void>;
  removeQueued: (id: string) => void;
  cancel: (jobId: string) => Promise<void>;
  refreshJobs: () => Promise<void>;
  seek: (ms: number) => void;
  togglePlay: () => void;
  toggleMute: () => void;
}

export function useExportWorkspace(): WorkspaceController {
  const [source] = useState<SourceMetadata>(() => readSourceMetadata());
  const [config, setConfig] = useState<ExportConfiguration>(() =>
    coerceConfig(defaultConfig(readSourceMetadata())),
  );
  // The application-level profile is the default for new export configs and
  // stays authoritative when the user changes it in Preferences. An explicit
  // export-workspace selection is kept until that global selection changes.
  const preferredRenderingProfile = useSyncExternalStore(
    subscribeAppPreferences,
    getRenderingProfile,
    getRenderingProfile,
  );
  const [capabilities, setCapabilities] = useState<ExportCapabilities | null>(null);
  const [jobs, setJobs] = useState<ExportJobWire[]>([]);
  const [queuedJobs, setQueuedJobs] = useState<QueuedJob[]>([]);
  const [jobMeta, setJobMeta] = useState<Record<string, JobMeta>>({});
  const [activePreset, setActivePreset] = useState("custom");
  const [savedPresets, setSavedPresets] = useState<SavedPreset[]>(() => loadSavedPresets());
  const [native] = useState(() => (typeof window !== "undefined" ? isNativeShell() : false));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [queueOpen, setQueueOpen] = useState(false);
  const [currentTimeMs, setCurrentTimeMs] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [preview, setPreview] = useState<WorkspaceController["preview"]>(null);
  const [frameError, setFrameError] = useState<string | null>(null);
  const currentTimeRef = useRef(currentTimeMs);
  currentTimeRef.current = currentTimeMs;
  const pausedPreviewTime = playing ? null : currentTimeMs;
  const metaRef = useRef<Record<string, JobMeta>>({});
  const queueSeqRef = useRef(0);
  const configRef = useRef(config);
  configRef.current = config;

  useEffect(() => {
    setConfig((current) =>
      current.renderingProfile === preferredRenderingProfile
        ? current
        : { ...current, renderingProfile: preferredRenderingProfile },
    );
    setActivePreset("custom");
  }, [preferredRenderingProfile]);

  const update = useCallback(
    (patch: Partial<ExportConfiguration> | ((c: ExportConfiguration) => ExportConfiguration)) => {
      setConfig((current) =>
        typeof patch === "function"
          ? patch(current)
          : { ...current, ...patch },
      );
      setActivePreset("custom");
    },
    [],
  );

  const refreshJobs = useCallback(async () => {
    const next = await fetchExportStatus();
    setJobs(next);
    setJobMeta((previous) => {
      const merged = mergeStatus(previous, next, configRef.current);
      metaRef.current = merged;
      return merged;
    });
  }, []);

  useEffect(() => {
    if (!native) return;
    void fetchCapabilities().then((caps) => {
      const resolved = caps ?? emptyCapabilities();
      setCapabilities(resolved);
      // A capability report can arrive after the user picked a codec: re-check
      // the canonical config so no unsupported value survives the round-trip.
      setConfig((current) => coerceConfig(current, resolved));
    });
    void refreshJobs();
    const unprogress = listenNativeEvent<ExportProgressWire>("octavius://export-progress", (payload) => {
      metaRef.current = mergeProgress(metaRef.current, payload, configRef.current);
      void refreshJobs();
    });
    const undone = listenNativeEvent<ExportDoneWire>("octavius://export-done", () => {
      void refreshJobs();
    });
    const untick = listenNativeEvent<PlaybackTick>("octavius://playback-tick", (payload) => {
      if (typeof payload.playhead_ms === "number") setCurrentTimeMs(payload.playhead_ms);
      if (typeof payload.playing === "boolean") setPlaying(payload.playing);
    });
    const timer = setInterval(() => void refreshJobs(), 1500);
    return () => {
      unprogress?.();
      undone?.();
      untick?.();
      clearInterval(timer);
    };
  }, [native, refreshJobs]);

  const [previewRevision, setPreviewRevision] = useState(0);
  useEffect(() => {
    if (!native) return;
    const stop = listenNativeEvent("octavius://project-changed", () => {
      setPreviewRevision((revision) => revision + 1);
    });
    return () => { stop?.(); };
  }, [native]);

  useEffect(() => {
    if (!native || !source.width || !source.height) return;
    const longest = Math.max(source.width, source.height);
    const scale = Math.min(1, 720 / longest);
    const width = Math.max(16, Math.round(source.width * scale));
    const height = Math.max(16, Math.round(source.height * scale));
    let cancelled = false;
    let inFlight = false;
    let retryTimer: ReturnType<typeof setTimeout> | null = null;
    let retries = 0;
    let activeRequest: number | null = null;
    setPreview(null);
    const request = () => {
      if (inFlight) return;
      inFlight = true;
      const reqId = nextExportPreviewRequestId();
      activeRequest = reqId;
      void renderPreviewFrame(Math.max(0, currentTimeRef.current), width, height, invokeNative, reqId)
        .then((frame) => {
          if (cancelled || !frame) return;
          setPreview({
            dataUrl: `data:image/png;base64,${frame.pngBase64}`,
            width: frame.width,
            height: frame.height,
          });
          setFrameError(null);
          retries = 0;
        })
        .catch((reason: unknown) => {
          if (cancelled) return;
          const message = reason instanceof Error ? reason.message : String(reason);
          if (message.includes("preview render superseded") && retries < 4) {
            if (retryTimer !== null) clearTimeout(retryTimer);
            retryTimer = setTimeout(() => {
              retryTimer = null;
              request();
            }, 100 * 2 ** retries++);
          } else {
            setFrameError(message);
          }
        }).finally(() => {
          inFlight = false;
          if (activeRequest === reqId) activeRequest = null;
        });
    };
    // Playback ticks arrive more often than the seek debounce. Keep one
    // private still in flight and sample the newest time on the next tick.
    const timer = setTimeout(request, playing ? 0 : 140);
    const interval = playing ? setInterval(request, 250) : null;
    return () => {
      cancelled = true;
      if (activeRequest !== null) cancelExportPreview(activeRequest);
      clearTimeout(timer);
      if (retryTimer !== null) clearTimeout(retryTimer);
      if (interval !== null) clearInterval(interval);
    };
  }, [native, playing, pausedPreviewTime, source.width, source.height, previewRevision]);

  const choosePreset = useCallback(
    (id: string) => {
      const preset = presetById(id);
      if (!preset) return;
      const availability = preset.availability(capabilities);
      if (!availability.available) {
        setError(availability.reason ?? "This preset is not supported by the current shell.");
        return;
      }
      setConfig(applyPreset(id, config, capabilities));
      setActivePreset(id);
      setError(null);
    },
    [capabilities, config],
  );

  const savePreset = useCallback(() => {
    setSavedPresets((previous) => {
      const next = [
        ...previous,
        {
          name: `Preset ${previous.length + 1} · ${config.container.toUpperCase()}`,
          config: coerceConfig(config, capabilities),
        },
      ];
      persistSavedPresets(next);
      return next;
    });
  }, [config, capabilities]);

  const chooseSavedPreset = useCallback(
    (index: number) => {
      const saved = savedPresets[index];
      if (!saved) return;
      setConfig(coerceConfig(saved.config, capabilities));
      setActivePreset("custom");
    },
    [savedPresets, capabilities],
  );

  const launchExport = useCallback(
    async (chosen: ExportConfiguration, openQueueAfter: boolean) => {
      setBusy(true);
      setError(null);
      const meta: JobMeta = {
        startedAt: Date.now(),
        lastProgressAt: Date.now(),
        progress: 0,
        config: chosen,
      };
      try {
        const args = startArgsFromConfig(chosen, source, capabilities);
        const jobId = await startExport(args);
        if (!jobId) throw new Error("The shell did not return an export job id.");
        metaRef.current = { ...metaRef.current, [jobId]: meta };
        setJobMeta((previous) => ({ ...previous, [jobId]: meta }));
        setQueueOpen(openQueueAfter);
        await refreshJobs();
      } catch (reason) {
        setError(reason instanceof Error ? reason.message : String(reason));
      } finally {
        setBusy(false);
      }
    },
    [capabilities, source, refreshJobs],
  );

  const start = useCallback(
    async (kind: "export" | "queue") => {
      if (!native) {
        setError("Export requires the native desktop shell.");
        setQueueOpen(true);
        return;
      }
      const chosen = coerceConfig(config, capabilities);
      if (kind === "queue") {
        // Issue #11: Queue defers rendering. The settings snapshot is held
        // locally (status "Queued" in the panel) and only reaches the native
        // exporter when the user presses Start on that entry — matching the
        // Resolve Deliver-page model. Previously Queue started the render
        // immediately and merely opened the panel afterwards.
        queueSeqRef.current += 1;
        const entry: QueuedJob = {
          id: `local-${Date.now()}-${queueSeqRef.current}`,
          name: `${chosen.container.toUpperCase()} · ${chosen.video.codec.toUpperCase()} ${chosen.video.width}×${chosen.video.height}`,
          config: chosen,
          queuedAt: Date.now(),
        };
        setQueuedJobs((previous) => enqueueJob(previous, entry));
        setQueueOpen(true);
        return;
      }
      await launchExport(chosen, false);
    },
    [native, config, capabilities, launchExport],
  );

  const startQueued = useCallback(
    async (id: string) => {
      const entry = queuedJobs.find((job) => job.id === id);
      if (!entry) return;
      setQueuedJobs((previous) => dequeueJob(previous, id));
      await launchExport(coerceConfig(entry.config, capabilities), true);
    },
    [queuedJobs, capabilities, launchExport],
  );

  const removeQueued = useCallback((id: string) => {
    setQueuedJobs((previous) => dequeueJob(previous, id));
  }, []);

  const cancel = useCallback(async (jobId: string) => {
    try {
      await cancelExport(jobId);
      await refreshJobs();
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    }
  }, [refreshJobs]);

  const seek = useCallback(
    (ms: number) => {
      const total = Math.max(0, source.durationMs ?? 0);
      const next = Math.min(total, Math.max(0, ms));
      setCurrentTimeMs(next);
      if (native) void invokeNative("octavius_playback_seek", { timeMs: next });
    },
    [native, source.durationMs],
  );

  const togglePlay = useCallback(() => {
    if (!native) return;
    // PRA-06-FU1: play on an empty timeline now rejects explicitly
    // (refused) instead of resolving to a paused snapshot — swallow here
    // so the fire-and-forget toggle never surfaces an unhandled rejection.
    invokeNative(playing ? "octavius_playback_pause" : "octavius_playback_play")?.catch(() => undefined);
  }, [native, playing]);

  const toggleMute = useCallback(() => {
    update((current) => ({ ...current, audio: { ...current.audio, enabled: !current.audio.enabled } }));
  }, [update]);

  return {
    config,
    capabilities,
    source,
    jobs,
    queuedJobs,
    jobMeta,
    activePreset,
    savedPresets,
    native,
    busy,
    error,
    queueOpen,
    setQueueOpen,
    currentTimeMs,
    playing,
    preview,
    frameError,
    update,
    choosePreset,
    chooseSavedPreset,
    savePreset,
    start,
    startQueued,
    removeQueued,
    cancel,
    refreshJobs,
    seek,
    togglePlay,
    toggleMute,
  };
}
