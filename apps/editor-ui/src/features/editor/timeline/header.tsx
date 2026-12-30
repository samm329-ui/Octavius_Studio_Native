import { Button } from "@/components/ui/button";
import { LAYER_DELETE, ACTIVE_SPLIT, LAYER_CLONE, PLAYER_PAUSE, PLAYER_PLAY } from "../constants/events";
import { formatTimecode } from "../utils/time";
import { ZoomIn, ZoomOut, ChevronLeft, ChevronRight, Captions, Upload, Magnet, Bookmark } from "lucide-react";
import { fitZoom, ZOOM_MAX, ZOOM_MIN } from "../engine/time-scale";
import { useEffect, useState, useCallback, useRef, useSyncExternalStore } from "react";
import { useIsLargeScreen } from "@/hooks/use-media-query";
import { useTimelineOffsetX } from "../hooks/use-timeline-offset";
import { useEngineSelection, useEngineSelector, useEngineDispatch, useEngineZoom, useEnginePlayhead } from "../engine/engine-provider";
import { usePanelSelection } from "../layout/editor-context";
import { selectDuration, selectFps, selectNaturalEndMs, selectActiveClip } from "../engine/selectors";
import { deleteClips, setZoom, setPlayhead, setPlaying as setEnginePlaying, setMarkIn, setMarkOut } from "../engine/commands";
import { engineStore } from "../engine/engine-core";
import { driveNativeTransport, isNativeTransportDriving, isNativeTransportPlayPending, subscribeNativePlayPending } from "../player/native-transport-driver";
import { driveNativeAudio } from "../player/native-audio-driver";
import { createTrack, nanoid, type Clip, type EditorCommand } from "../engine/engine-core";
import { addTrack, addClip, setSelection } from "../engine/commands";
import { dispatchEditorCommands } from "../bridge/dispatch-facade";
import { isNativeShell } from "../bridge/native-event-bridge";
import { selectTracksByGroup } from "../engine/selectors";
import { createPortal } from "react-dom";
import AutoCaptionModal from "./auto-caption-modal";
import type { AutoCaptionConfig } from "./auto-caption-modal";
import ModelSetupDialog from "../captions/model-setup-dialog";
import { buildCaptionClips, captionPlacementFromClip, type CaptionSourceMapping } from "../captions/caption-timeline";
import { languageName } from "../captions/caption-languages";
import { autoCaptionEffectsDetails, AUTO_CAPTION_HIGHLIGHT_COLOR } from "../captions/auto-caption-effects";
import { CAPTION_COPY, friendlyCaptionError, friendlyCaptionStage, friendlyCaptionWarning } from "../captions/caption-copy";
import {
	cancelCaptionGeneration,
	createCaptionGenerateJobId,
	generateCaptionsNative,
	isProfileInstalled,
	listenCaptionProgress,
	probeCaptions,
	type CaptionProfileId,
} from "../bridge/native-captions-client";
import { canHandleSurfaceShortcut } from "../hooks/surface-shortcut-guard";
import { useCaptionImport } from "../hooks/use-caption-import";
import CaptionImportDialog from "./caption-import-dialog";
import { getProjectSwitchGeneration, isProjectSwitchInProgress } from "../bridge/project-switch";

const IconPlayerPlayFilled = ({ size }: { size: number }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    viewBox="0 0 24 24"
    fill="currentColor"
  >
    <path stroke="none" d="M0 0h24v24H0z" fill="none" />
    <path d="M6 4v16a1 1 0 0 0 1.524 .852l13 -8a1 1 0 0 0 0 -1.704l-13 -8a1 1 0 0 0 -1.524 .852z" />
  </svg>
);

/**
 * Live timecode + frame counter as ISOLATED leaves.
 *
 * Header itself must NOT subscribe to the frame clock: useEnginePlayhead at
 * the native clock's store tick rate (~30Hz) is the only subscription here
 * (Phase 4 - the old
 * per-frame player subscription is gone with the Remotion player). These
 * used to live in the Header root, re-rendering the whole 900-line toolbar
 * per frame just to move two text nodes. As leaves, only the two tiny text
 * nodes reconcile.
 */
const LiveTimecode = () => {
  const playheadTime = useEnginePlayhead();
  const fps = useEngineSelector(selectFps);
  return (
    <div
      className="studio-timecode text-[13px] font-semibold text-zinc-100 tabular-nums"
      style={{
        display: "flex",
        justifyContent: "center",
        minWidth: "82px"
      }}
      id="video-current-time"
    >
      {formatTimecode(playheadTime || 0, fps || 30)}
    </div>
  );
};

const LiveFrameCounter = () => {
  // Phase 4: frames derive from the engine playhead (the native clock's
  // mirror), not the unmounted player element.
  const playheadMs = useEnginePlayhead();
  const fps = useEngineSelector(selectFps) || 30;
  const currentFrame = Math.floor((playheadMs / 1000) * fps);
  return (
    <span className="hidden @[1100px]:inline-block px-1 text-muted-foreground text-[10px] ml-1 tabular-nums">
      Frame {currentFrame}
    </span>
  );
};

const IconPlayerPauseFilled = ({ size }: { size: number }) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    viewBox="0 0 24 24"
    fill="currentColor"
  >
    <path stroke="none" d="M0 0h24v24H0z" fill="none" />
    <path d="M9 4h-2a2 2 0 0 0 -2 2v12a2 2 0 0 0 2 2h2a2 2 0 0 0 2 -2v-12a2 2 0 0 0 -2 -2z" />
    <path d="M17 4h-2a2 2 0 0 0 -2 2v12a2 2 0 0 0 2 2h2a2 2 0 0 0 2 -2v-12a2 2 0 0 0 -2 -2z" />
  </svg>
);

interface HeaderProps {
  /** Snap toggle folded into this toolbar row (was a separate 24px strip). */
  snapEnabled?: boolean;
  onToggleSnap?: () => void;
  onAddMarker?: () => void;
}

interface CaptionReviewItem {
  text: string;
  from: number;
  to: number;
}

interface PendingCaptionApply {
  projectGeneration: ReturnType<typeof getProjectSwitchGeneration>;
  commands: EditorCommand[];
  clipIds: string[];
  preview: CaptionReviewItem[];
  sourceName: string;
  requestedLanguage: string | null;
  detectedLanguage: string | null;
  detectedLanguages: string[];
  mixedLanguage: boolean;
  speakerCount: number | null;
  warnings: string[];
}

interface CaptionGenerationTarget {
  clip: any;
  sourcePath: string;
  sourceName: string;
  assetId: string;
  rangeStartS?: number;
  rangeEndS?: number;
  sourceOffsetMs: number;
  timelineOffsetMs: number;
  sourceMapping: CaptionSourceMapping;
}

const Header = ({ snapEnabled, onToggleSnap, onAddMarker }: HeaderProps = {}) => {
  const engineSelection = useEngineSelection();
  const { selectedPanel } = usePanelSelection();
  const engineDispatch = useEngineDispatch();
  const engineZoom = useEngineZoom();
  const sequenceDuration = useEngineSelector(selectDuration);
  const fps = useEngineSelector(selectFps);
  const naturalEndMs = useEngineSelector(selectNaturalEndMs);
  
  const clipDuration = sequenceDuration;
  
  const isLargeScreen = useIsLargeScreen();

  // Timecode + frame counter render as isolated leaves (LiveTimecode /
  // LiveFrameCounter) Ã¢â‚¬â€ the Header root must NOT subscribe to the frame
  // clock, or the entire toolbar re-renders 30-60x/sec during playback.
  const safeFps = fps || 30;
  const safeDuration = clipDuration;
  
  // Derive playing state from engine store
  const isPlaying = useEngineSelector((s) => s.ui?.isPlaying ?? false);
  // Issue #1: surface the native preroll window on the transport button
  // instead of looking identical to an idle Play button for up to ~500 ms+.
  const playPending = useSyncExternalStore(
    subscribeNativePlayPending,
    isNativeTransportPlayPending,
    () => false,
  );
  const markIn = useEngineSelector((s) => s.ui?.markIn ?? null);
  const markOut = useEngineSelector((s) => s.ui?.markOut ?? null);
  const [showAutoCaption, setShowAutoCaption] = useState(false);
  const [showModelSetup, setShowModelSetup] = useState(false);
  // F8: the chosen caption model profile is a durable user preference, not
  // component state. It is restored across sessions and only ever honoured
  // when that profile is still verified-installed (checked at generation).
  const captionProfileStorageKey = "octavius.captionProfile";
  const [captionProfile, setCaptionProfileState] = useState<CaptionProfileId | null>(() => {
    try {
      const stored = globalThis.localStorage?.getItem(captionProfileStorageKey);
      return stored === "quality" || stored === "lite" ? stored : null;
    } catch {
      return null;
    }
  });
  const setCaptionProfile = useCallback((profile: CaptionProfileId | null) => {
    setCaptionProfileState(profile);
    try {
      if (profile) globalThis.localStorage?.setItem(captionProfileStorageKey, profile);
      else globalThis.localStorage?.removeItem(captionProfileStorageKey);
    } catch {
      // Storage unavailable: the selection still applies for this session.
    }
  }, []);
  const [isGenerating, setIsGenerating] = useState(false);
  const [isApplyingCaptions, setIsApplyingCaptions] = useState(false);
  const [pendingCaptionApply, setPendingCaptionApply] = useState<PendingCaptionApply | null>(null);
  const [generationProgress, setGenerationProgress] = useState(0);
  const [generationStatus, setGenerationStatus] = useState("");
  const [selectedMediaName, setSelectedMediaName] = useState<string>("");
  const [selectedMediaType, setSelectedMediaType] = useState<"video" | "audio">("video");
  const [notice, setNotice] = useState("");
  const noticeTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const pendingCaptionConfigRef = useRef<AutoCaptionConfig | null>(null);
  const captionJobRef = useRef<string | null>(null);
  const activeCaptionJobRef = useRef<string | null>(null);
  useEffect(() => () => {
    const jobId = activeCaptionJobRef.current;
    captionJobRef.current = null;
    activeCaptionJobRef.current = null;
    if (jobId) void cancelCaptionGeneration(jobId).catch(() => {
      console.warn("[captions] Native cancellation could not be confirmed");
    });
  }, []);
  const captionImportInputRef = useRef<HTMLInputElement | null>(null);
  const {
    pending: pendingCaptionImport,
    isImporting: isImportingCaptions,
    error: captionImportError,
    prepareImport,
    applyImport,
    cancelImport,
  } = useCaptionImport();

  const showNotice = useCallback((message: string) => {
    setNotice(message);
    if (noticeTimerRef.current) clearTimeout(noticeTimerRef.current);
    noticeTimerRef.current = setTimeout(() => setNotice(""), 4500);
  }, []);
  
  const computedDuration = Math.round(naturalEndMs > 0 ? naturalEndMs : sequenceDuration);

  const handleAutoCaption = async (config: AutoCaptionConfig, profileOverride?: CaptionProfileId) => {
    // Any completed run consumes the pending request; a fresh gate re-arms it.
    pendingCaptionConfigRef.current = null;
    const state = engineStore.getState();
    const selection = state.ui?.selection || [];
    const clips = state.clips;
    const uploads: any[] = state.uploads || [];
    const markIn = state.ui?.markIn;
    const markOut = state.ui?.markOut;

    const findUpload = (clip: any) => {
      const src = clip.details?.src as string | undefined;
      let upload = uploads.find((u: any) => u.id === clip.assetId);
      if (!upload && src) upload = uploads.find((u: any) => u.objectUrl === src);
      if (!upload && clip.name) upload = uploads.find((u: any) => u.fileName === clip.name);
      return upload;
    };

    const selectedMedia = selection
      .map((id: string) => clips[id])
      .filter((clip: any) => clip && (clip.type === "video" || clip.type === "audio"));
    const allMedia = Object.values(clips)
      .filter((clip: any) => clip && (clip.type === "video" || clip.type === "audio"))
      .sort((a: any, b: any) => (a.display?.from ?? 0) - (b.display?.from ?? 0));

    const scope = config.scope ?? "selected";
    let routedMedia = selectedMedia;
    if (scope === "timeline") {
      routedMedia = allMedia;
    } else if (scope === "region") {
      if (typeof markIn !== "number" || typeof markOut !== "number" || markOut <= markIn) {
        showNotice("Set timeline mark in and mark out before generating a region.");
        return;
      }
      routedMedia = allMedia.filter((clip: any) =>
        clip.display && clip.display.to > markIn && clip.display.from < markOut,
      );
    } else if (scope === "source") {
      routedMedia = selectedMedia.length > 0 ? selectedMedia : allMedia.slice(0, 1);
    } else if (scope === "custom") {
      routedMedia = selectedMedia.slice(0, 1);
    }

    if (routedMedia.length === 0) {
      showNotice(CAPTION_COPY.noMedia);
      return;
    }

    const sourceRangeAtTimeline = (
      timelineMs: number,
      placement: ReturnType<typeof captionPlacementFromClip>,
    ) => {
      const mapping = placement.sourceMapping;
      const speed = mapping.speedFactor;
      const trimmedEnd = mapping.trimToMs ?? Number.POSITIVE_INFINITY;
      if (mapping.reverse && Number.isFinite(trimmedEnd)) {
        return trimmedEnd - (timelineMs - placement.timelineOffsetMs) * speed;
      }
      return mapping.trimFromMs + (timelineMs - placement.timelineOffsetMs) * speed;
    };

    const targets: CaptionGenerationTarget[] = [];
    const skippedSources: string[] = [];
    for (const clip of routedMedia) {
      const upload = findUpload(clip);
      const sourcePath: string | undefined =
        upload?.nativePath || clip.details?.nativePath || (upload?.file as any)?.path;
      const sourceName: string = upload?.fileName || clip.name || "media";
      if (!sourcePath) {
        skippedSources.push(sourceName);
        continue;
      }
      const assetId: string = String(upload?.id ?? clip.assetId ?? sourceName);
      const trimFrom = Number.isFinite(clip.trim?.from) ? Number(clip.trim.from) : 0;
      const trimTo = Number.isFinite(clip.trim?.to) && clip.trim.to > trimFrom
        ? Number(clip.trim.to)
        : undefined;
      const placement = captionPlacementFromClip(clip);

      if (scope === "source") {
        targets.push({
          clip,
          sourcePath,
          sourceName,
          assetId,
          sourceOffsetMs: 0,
          timelineOffsetMs: placement.timelineOffsetMs,
          sourceMapping: { trimFromMs: 0, speedFactor: 1, reverse: false },
        });
      } else if (scope === "custom") {
        const startS = config.customStartS ?? 0;
        const endS = config.customEndS;
        targets.push({
          clip,
          sourcePath,
          sourceName,
          assetId,
          rangeStartS: startS,
          rangeEndS: endS,
          sourceOffsetMs: startS * 1000,
          timelineOffsetMs: placement.timelineOffsetMs,
          sourceMapping: {
            trimFromMs: startS * 1000,
            ...(endS !== undefined ? { trimToMs: endS * 1000 } : {}),
            speedFactor: 1,
            reverse: false,
          },
        });
      } else if (scope === "region") {
        const regionStart = Math.max(markIn as number, clip.display.from);
        const regionEnd = Math.min(markOut as number, clip.display.to);
        if (regionEnd <= regionStart) continue;
        const sourceStart = Math.max(trimFrom, sourceRangeAtTimeline(regionStart, placement));
        const sourceEnd = Math.min(trimTo ?? Number.POSITIVE_INFINITY, sourceRangeAtTimeline(regionEnd, placement));
        if (!(sourceEnd > sourceStart)) continue;
        targets.push({
          clip,
          sourcePath,
          sourceName,
          assetId,
          rangeStartS: sourceStart / 1000,
          rangeEndS: Number.isFinite(sourceEnd) ? sourceEnd / 1000 : undefined,
          sourceOffsetMs: sourceStart,
          timelineOffsetMs: placement.timelineOffsetMs,
          sourceMapping: placement.sourceMapping,
        });
      } else {
        targets.push({
          clip,
          sourcePath,
          sourceName,
          assetId,
          rangeStartS: trimFrom / 1000,
          rangeEndS: trimTo !== undefined ? trimTo / 1000 : undefined,
          sourceOffsetMs: trimFrom,
          timelineOffsetMs: placement.timelineOffsetMs,
          sourceMapping: placement.sourceMapping,
        });
      }
    }

    if (targets.length === 0) {
      showNotice(skippedSources.length > 0 ? CAPTION_COPY.noNativePath : CAPTION_COPY.noMedia);
      return;
    }

    // Model readiness is an explicit in-editor step, never an automatic
    // runtime install. If no verified profile is installed, open the chooser.
    const probe = await probeCaptions();
    if (!probe) {
      showNotice(CAPTION_COPY.offline);
      return;
    }
    const readyProfile = probe.profiles.find((p) => isProfileInstalled(p));
    if (!readyProfile) {
      // Remember the request so setup completion can resume it automatically.
      pendingCaptionConfigRef.current = config;
      setShowModelSetup(true);
      showNotice(CAPTION_COPY.needModel);
      return;
    }
    // Profile precedence (F8): an explicit setup choice wins; then the
    // persisted preference, but only while it is still verified-installed;
    // then the probe's device recommendation; then any installed profile.
    const preferredProfile = captionProfile
      && probe.profiles.some((p) => p.id === captionProfile && isProfileInstalled(p))
      ? captionProfile
      : null;
    const recommendedInstalled = probe.profiles.find(
      (p) => p.id === probe.capabilities.recommendedProfile && isProfileInstalled(p),
    );
    const profile: CaptionProfileId =
      profileOverride ?? preferredProfile ?? recommendedInstalled?.id ?? readyProfile.id;
    setCaptionProfile(profile);

    const intensityMap: Record<number, string> = {
      0: "none",
      1: "light",
      2: "medium",
      3: "aggressive",
    };
    const intensity = intensityMap[config.powerLevel] ?? "medium";

    setIsGenerating(true);
    setGenerationProgress(0);
    setGenerationStatus(CAPTION_COPY.transcribing);
    const jobId = createCaptionGenerateJobId();
    const projectGeneration = getProjectSwitchGeneration();
    let progressActive = true;
    captionJobRef.current = jobId;
    const unlistenProgress = listenCaptionProgress((ev) => {
      if (!progressActive || ev.jobId !== activeCaptionJobRef.current || captionJobRef.current !== jobId) return;
      setGenerationStatus(friendlyCaptionStage(ev.stage));
      setGenerationProgress(Math.max(0, Math.min(100, ev.percent)));
    });

    try {
      const generated: Array<{ target: CaptionGenerationTarget; result: NonNullable<Awaited<ReturnType<typeof generateCaptionsNative>>> }> = [];
      for (const target of targets) {
        if (captionJobRef.current !== jobId || getProjectSwitchGeneration() !== projectGeneration || isProjectSwitchInProgress()) {
          return;
        }
        const targetJobId = createCaptionGenerateJobId();
        activeCaptionJobRef.current = targetJobId;
        setGenerationStatus(`Transcribing ${target.sourceName}…`);
        let result: Awaited<ReturnType<typeof generateCaptionsNative>>;
        try {
          result = await generateCaptionsNative({
            sourcePath: target.sourcePath,
            language: config.language,
            intensity,
            profile,
            wordsPerLine: config.wordsPerSentence,
            rangeStartS: target.rangeStartS,
            rangeEndS: target.rangeEndS,
            detectSpeakers: config.detectSpeakers ?? false,
            jobId: targetJobId,
          });
        } finally {
          if (activeCaptionJobRef.current === targetJobId) activeCaptionJobRef.current = null;
        }
        if (captionJobRef.current !== jobId || getProjectSwitchGeneration() !== projectGeneration || isProjectSwitchInProgress()) {
          return;
        }
        if (!result || result.jobId !== targetJobId) throw new Error(CAPTION_COPY.offline);
        generated.push({ target, result });
      }
      progressActive = false;

      setGenerationStatus(CAPTION_COPY.building);

      // Layer boundaries and pauses are preserved; every emitted caption and
      // word is clamped into a strictly increasing timeline range. CP-4:
      // word times are source-media times, placed through the media clip's
      // own trim/speed mapping Ã¢â‚¬â€ not just its timeline position Ã¢â‚¬â€ so a
      // trimmed or sped-up clip's captions land where the speech plays.
      const fontInfo = {
        fontFamily: "Inter Variable",
        fontSize: 32,
      };
      const defaultHighlightColor = AUTO_CAPTION_HIGHLIGHT_COLOR;
      const defaultWordBehavior = {
        mode: "currentWord" as const,
        activeWordColor: defaultHighlightColor,
        highlightBackground: defaultHighlightColor,
        inactiveWordOpacity: 0.4,
      };
      const stateAtBuild = engineStore.getState();
      const currentCaptions = Object.values(stateAtBuild.clips)
        .filter((clip: any) => clip?.type === "caption");
      const isManualCaption = (caption: any) => {
        const generatedFor = caption.metadata?.generatedCaptionFor;
        if (
          !generatedFor
          || caption.metadata?.manuallyEdited === true
          || caption.details?.manuallyEdited === true
          || generatedFor.manuallyEdited === true
        ) return true;
        const storedWords = Array.isArray(caption.details?.words)
          ? caption.details.words.map((word: any) => word.word).join(" ").trim()
          : "";
        const storedText = typeof caption.details?.text === "string"
          ? caption.details.text.trim()
          : "";
        return storedWords.length > 0 && storedText !== storedWords;
      };
      const manualRanges = currentCaptions
        .filter(isManualCaption)
        .map((caption: any) => ({ from: caption.display.from, to: caption.display.to }));
      const generatedAt = Date.now();
      const revision = nanoid();
      const warnings = new Set<string>();
      for (const skipped of skippedSources) {
        warnings.add(`Skipped a clip without a local source path: ${skipped}`);
      }

      const staged: Array<{ spec: any; metadata: Record<string, unknown> }> = [];
      for (const { target, result } of generated) {
        const placement = {
          timelineOffsetMs: target.timelineOffsetMs,
          sourceMapping: target.sourceMapping,
        };
        const built = buildCaptionClips({
          layers: result.layers,
          wordsPerLine: config.wordsPerSentence,
          timelineOffsetMs: placement.timelineOffsetMs,
          sourceOffsetMs: target.sourceOffsetMs,
          sourceMapping: placement.sourceMapping,
          makeId: nanoid,
        });
        // Display copy only: raw native codes stay in clip metadata below.
        for (const warning of result.warnings) warnings.add(friendlyCaptionWarning(warning));
        if (result.mixedLanguage) warnings.add(`Mixed-language speech detected in ${target.sourceName}. Review caption spelling.`);
        if (scope === "region") {
          for (const cap of built) {
            if (cap.from < (markOut as number) && cap.to > (markIn as number)) {
              staged.push({ spec: cap, metadata: { target, result } });
            }
          }
        } else {
          for (const cap of built) staged.push({ spec: cap, metadata: { target, result } });
        }
      }

      const filtered = staged.filter(({ spec }) =>
        !manualRanges.some((range) => spec.from < range.to && spec.to > range.from),
      );
      if (filtered.length !== staged.length) {
        warnings.add("Captions overlapping manually edited captions were not staged.");
      }
      if (filtered.length === 0) {
        throw new Error(CAPTION_COPY.noSpeech);
      }

      const newFrom = Math.min(...filtered.map(({ spec }) => spec.from));
      const newTo = Math.max(...filtered.map(({ spec }) => spec.to));
      const assets = new Set(targets.map((target) => target.assetId));
      const staleIds = currentCaptions
        .filter((caption: any) => {
          const generatedFor = caption.metadata?.generatedCaptionFor;
          if (!generatedFor || isManualCaption(caption)) return false;
          const oldAsset = generatedFor.sourceAssetId ?? generatedFor.sourceName;
          const assetMatch = assets.has(String(oldAsset))
            || targets.some((target) => target.sourceName === generatedFor.sourceName);
          if (!assetMatch) return false;
          if (!(caption.display?.to > newFrom && caption.display?.from < newTo)) return false;
          if (generatedFor.rangeStartS === undefined && generatedFor.rangeEndS === undefined) return true;
          const oldStart = generatedFor.rangeStartS ?? 0;
          const oldEnd = generatedFor.rangeEndS ?? Number.POSITIVE_INFINITY;
          return targets.some((target) => {
            const newStart = target.rangeStartS ?? 0;
            const newEnd = target.rangeEndS ?? Number.POSITIVE_INFINITY;
            return oldStart < newEnd && oldEnd > newStart;
          });
        })
        .map((caption: any) => caption.id as string);

      const subtitleTracks = selectTracksByGroup("subtitle")(stateAtBuild);
      let track = subtitleTracks[0];
      const createCmds: EditorCommand[] = [];
      if (staleIds.length > 0) createCmds.push(deleteClips(staleIds));
      if (track?.locked) {
        throw new Error(CAPTION_COPY.lockedTrack);
      }
      if (!track) {
        track = createTrack("caption", { name: "S1", order: 0 });
        createCmds.push(addTrack(track));
      }

      const clipIds: string[] = [];
      const preview: CaptionReviewItem[] = [];
      for (const { spec, metadata } of filtered) {
        const { target, result } = metadata as {
          target: CaptionGenerationTarget;
          result: Awaited<ReturnType<typeof generateCaptionsNative>> & object;
        };
        const words = spec.words.map((word: any) => ({
          word: word.word,
          start: word.startMs,
          end: word.endMs,
          is_keyword: word.isKeyword ?? word.isPower,
          is_power: word.isPower,
          alignment: word.alignment,
          timingConfidence: word.timingConfidence,
          speaker: word.speaker ?? null,
          speakerOverlap: word.speakerOverlap ?? false,
        }));
        const id = spec.id || nanoid();
        const generatedFor = {
          sourceName: target.sourceName,
          sourceAssetId: target.assetId,
          sourcePath: target.sourcePath,
          jobId: result.jobId,
          revision,
          generatedAt,
          scope,
          requestedLanguage: result.requestedLanguage,
          detectedLanguage: result.detectedLanguage,
          rangeStartS: target.rangeStartS ?? 0,
          rangeEndS: target.rangeEndS,
        };
        createCmds.push(addClip({
          id,
          type: "caption",
          trackId: track.id,
          name: "Caption",
          display: { from: spec.from, to: spec.to },
          trim: { from: 0, to: spec.to - spec.from },
          transform: {
            x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1,
            flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5,
          },
          details: {
            text: spec.text,
            fontSize: fontInfo.fontSize,
            fontFamily: fontInfo.fontFamily,
            textAlign: "center",
            words,
            color: "#FFFFFF",
            wordBehavior: defaultWordBehavior,
            ...autoCaptionEffectsDetails(),
            colors: { highlight: defaultHighlightColor },
            appearedColor: "#FFFFFF",
            activeColor: "#A0D83E",
            activeFillColor: "transparent",
          },
          appliedEffects: [],
          effectIds: [],
          keyframeIds: [],
          metadata: {
            sourceUrl: target.sourceName,
            words,
            generatedCaptionFor: generatedFor,
            requestedLanguage: result.requestedLanguage,
            detectedLanguage: result.detectedLanguage,
            warnings: result.warnings,
          },
        } as Clip, track.id));
        clipIds.push(id);
        preview.push({ text: spec.text, from: spec.from, to: spec.to });
      }

      // One caption-generation gesture, one ordered native batch: the Rust
      // reducer declines an ADD_CLIP whose lane does not exist yet, and a
      // Review the complete batch before applying its ordered native commands.
      if (captionJobRef.current !== jobId || getProjectSwitchGeneration() !== projectGeneration || isProjectSwitchInProgress()) {
        return;
      }
      setPendingCaptionApply({
        commands: createCmds,
        clipIds,
        preview,
        projectGeneration,
        sourceName: generated[0].target.sourceName,
        requestedLanguage: generated[0].result.requestedLanguage,
        detectedLanguage: generated[0].result.detectedLanguage,
        detectedLanguages: Array.from(new Set(generated.flatMap(({ result }) => result.detectedLanguages))),
        mixedLanguage: generated.some(({ result }) => result.mixedLanguage),
        speakerCount: generated[0].result.speakerCount ?? null,
        warnings: Array.from(warnings),
      });
      setGenerationProgress(100);
    } catch (err: any) {
      if (captionJobRef.current === jobId && !isProjectSwitchInProgress() && getProjectSwitchGeneration() === projectGeneration) {
        console.error("Caption generation failed:", err);
        showNotice(friendlyCaptionError(err));
      }
    } finally {
      unlistenProgress?.();
      if (captionJobRef.current === jobId || !captionJobRef.current) {
        captionJobRef.current = null;
        setIsGenerating(false);
        setGenerationProgress(0);
        setGenerationStatus("");
      }
    }
  };

  const applyPendingCaptions = async () => {
    if (!pendingCaptionApply || isApplyingCaptions) return;
    if (isProjectSwitchInProgress() || getProjectSwitchGeneration() !== pendingCaptionApply.projectGeneration) {
      setPendingCaptionApply(null);
      showNotice(CAPTION_COPY.failure);
      return;
    }
    setIsApplyingCaptions(true);
    setGenerationStatus("Applying captions…");
    try {
      const applied = await dispatchEditorCommands(pendingCaptionApply.commands);
      if (isProjectSwitchInProgress() || getProjectSwitchGeneration() !== pendingCaptionApply.projectGeneration) return;
      if (applied !== true && isNativeShell()) throw new Error(CAPTION_COPY.failure);
      engineDispatch(setSelection(pendingCaptionApply.clipIds));
      showNotice(CAPTION_COPY.success);
      setPendingCaptionApply(null);
    } catch (err) {
      showNotice(friendlyCaptionError(err));
    } finally {
      setIsApplyingCaptions(false);
      setGenerationStatus("");
    }
  };

  const handleZoomChange = (newZoom: number) => {
    // Dispatch actual zoom value to engine
    engineDispatch(setZoom(newZoom));
  };

const handlePlay = () => {
    const s = engineStore.getState();
    const ph = s.ui?.playheadTime ?? 0;
    const inMs = s.ui?.markIn ?? null;
    const outMs = s.ui?.markOut ?? null;
    // If before markIn, snap to markIn. If past markOut, snap to markIn.
    // Otherwise play from current position.
    if (inMs != null && ph < inMs) {
      engineDispatch(setPlayhead(inMs), { skipHistory: true });
      void driveNativeTransport({ type: "seek", timeMs: inMs });
      void driveNativeAudio({ type: "seek", timeMs: inMs });
    } else if (outMs != null && ph >= outMs) {
      const restartMs = inMs ?? 0;
      engineDispatch(setPlayhead(restartMs), { skipHistory: true });
      void driveNativeTransport({ type: "seek", timeMs: restartMs });
      void driveNativeAudio({ type: "seek", timeMs: restartMs });
    }
    if (!isNativeTransportDriving()) {
      engineDispatch(setEnginePlaying(true), { skipHistory: true });
    }
    // W7.1 Ã¯Â¿Â½ make the Rust engine the transport authority when in the native
    // shell. Additive: the web play path above still drives the player element
    // for pixels; this additionally puts the native clock in charge so the
    // execution readout can prove `timeline.transport` is native.
    //
    // Phase 9 Ã¯Â¿Â½ the native audio sink rides the SAME intent. Both legs are
    // required: `installNativeAudioDriver` only arms the driver, and nothing
    // subscribes to the transport, so a Play that drives only the clock starts
    // the native video with NO native audio. Space (use-timeline-events) and the
    // preview transport already pair them; the header's own buttons did not.
    driveNativeTransport({ type: "play" });
    driveNativeAudio({ type: "play" });
  };

  const handlePause = () => {
    if (!isNativeTransportDriving()) {
      engineDispatch(setEnginePlaying(false), { skipHistory: true });
    }
    driveNativeTransport({ type: "pause" });
    driveNativeAudio({ type: "pause" });
  };

const handleFrameBack = () => {
    const engineState = engineStore.getState();
    const currentMs = engineState.ui?.playheadTime ?? 0;
    const markInMs = engineState.ui?.markIn ?? null;
    const frameMs = 1000 / safeFps;
    // Clamp so playhead doesn't go below markIn
    const minMs = markInMs != null ? markInMs : 0;
    const newMs = Math.max(minMs, currentMs - frameMs);
    if (newMs === currentMs) return;
    engineDispatch(setPlayhead(newMs));
    // Symmetry with `handleFrameForward` below: a frame step moves the playhead,
    // so BOTH the native clock and the native sink must follow. Stepping back
    // drove neither, so in the shell it moved only the web player Ã¯Â¿Â½ the native
    // transport and audio stayed where they were.
    driveNativeTransport({ type: "stepFrames", frames: -1 });
    driveNativeAudio({ type: "seek", timeMs: newMs });
  };

  const handleFrameForward = () => {
    const engineState = engineStore.getState();
    const currentMs = engineState.ui?.playheadTime ?? 0;
    const markOutMs = engineState.ui?.markOut ?? null;
    const frameMs = 1000 / safeFps;
    // Clamp so playhead doesn't go above markOut
    const maxMs = markOutMs != null ? markOutMs : Infinity;
    const newMs = Math.min(maxMs, currentMs + frameMs);
    if (newMs === currentMs) return;
    engineDispatch(setPlayhead(newMs));
    driveNativeTransport({ type: "stepFrames", frames: 1 });
    driveNativeAudio({ type: "seek", timeMs: newMs });
  };

  const handleMarkIn = () => {
    const state = engineStore.getState();
    const ph = state.ui?.playheadTime ?? 0;
    const current = state.ui?.markIn ?? null;
    if (current != null && Math.abs(current - ph) < 1) {
      engineDispatch(setMarkIn(null));
    } else {
      engineDispatch(setMarkIn(ph));
    }
  };

  const handleMarkOut = () => {
    const state = engineStore.getState();
    const ph = state.ui?.playheadTime ?? 0;
    const current = state.ui?.markOut ?? null;
    if (current != null && Math.abs(current - ph) < 1) {
      engineDispatch(setMarkOut(null));
    } else {
      engineDispatch(setMarkOut(ph));
    }
  };

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      const key = e.key.toLowerCase();
      const repeatable = key === "arrowleft" || key === "arrowright";
      if (!canHandleSurfaceShortcut(e, "program", selectedPanel, repeatable)) return;

      switch (key) {
        case "arrowleft":
          e.preventDefault();
          handleFrameBack();
          break;
        case "arrowright":
          e.preventDefault();
          handleFrameForward();
          break;
        case " ":
          e.preventDefault();
          // PRA-06: same pending-aware toggle decision as the button Ã¢â‚¬â€
          // Space during native preroll must pause, not re-issue Play.
          if (isPlaying || isNativeTransportPlayPending()) {
            handlePause();
          } else {
            handlePlay();
          }
          break;
        case "i":
          e.preventDefault();
          handleMarkIn();
          break;
        case "o":
          e.preventDefault();
          handleMarkOut();
          break;
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [handleFrameBack, handleFrameForward, handlePlay, handlePause, handleMarkIn, handleMarkOut, safeFps, isPlaying, selectedPanel]);

  // Mark In/Out loop for the live Remotion path.
  // The cached <video> path handles this inside useCachedPlayheadAdvance.
  // This subscriber covers the live Remotion player: when playhead
  // reaches markOut, seek the Remotion player back to markIn and
  // dispatch the playhead Ã¢â‚¬â€ keep playing (loop).
  useEffect(() => {
    if (markOut == null) return;
    const unsub = engineStore.subscribe(() => {
      const ui = engineStore.getState().ui;
      if (!ui?.isPlaying) return;
      const ph = ui.playheadTime || 0;
      const updatedOut = ui.markOut;
      const updatedIn = ui.markIn ?? 0;
      if (updatedOut != null && updatedOut > updatedIn && ph >= updatedOut) {
        engineDispatch(setPlayhead(updatedIn), { skipHistory: true });
      }
    });
    return unsub;
  }, [markOut]);

return (
    <div
      className="@container"
      style={{
        position: "relative",
        height: "44px",
        flex: "none",
        width: "100%",
        minWidth: "0"
      }}
    >
      <div
        className="flex h-full w-full items-center"
        style={{
          color: "#E6E8ED",
          letterSpacing: "0",
          lineHeight: "24px"
        }}
      >
        {/* Three functional groups on a symmetric grid: actions hug the left,
            transport+timecode sit dead-center, zoom hugs the right. (The old
            flex-1 center only centered within the leftover space, so equal
            side widths were required Ã¢â‚¬â€ they never are.) */}
        <div
          className="grid h-full w-full min-w-0 grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-2 px-2"
        >
          <div className="flex items-center gap-0.5 px-0.5 shrink-0 min-w-0 justify-self-start">
            <div className="flex items-center gap-0.5" role="group" aria-label="Captions">
            <Button
              onClick={() => {
                // Find the first media clip on timeline
                const state = engineStore.getState();
                const clips = state.clips;
                let foundName = "";
                let foundType: "video" | "audio" = "video";
                for (const clip of Object.values(clips)) {
                  if (clip && (clip.type === "video" || clip.type === "audio")) {
                    foundName = clip.name || "Untitled";
                    foundType = clip.type;
                    break;
                  }
                }
                setSelectedMediaName(foundName);
                setSelectedMediaType(foundType);
                setShowAutoCaption(true);
              }}
              variant={"outline"}
              size={"sm"}
              className="flex items-center gap-1 px-2 h-7 text-[11px] font-medium border border-transparent bg-transparent hover:bg-[rgba(255,255,255,0.05)] transition-colors"
              title="Generate Captions"
              aria-label="Generate Captions"
            >
              <Captions size={12} />
              <span className="hidden @[1100px]:inline">Generate Captions</span>
            </Button>

            <input
              ref={captionImportInputRef}
              type="file"
              accept=".srt,.vtt,text/plain,text/vtt"
              className="hidden"
              onChange={(e) => {
                const file = e.target.files?.[0];
                e.currentTarget.value = "";
                if (file) {
                  void prepareImport(file).then((failure) => {
                    if (failure) showNotice(failure);
                  });
                }
              }}
            />
            <Button
              onClick={() => captionImportInputRef.current?.click()}
              variant={"outline"}
              size={"sm"}
              className="flex items-center gap-1 px-2 h-7 text-[11px] font-medium border border-transparent bg-transparent hover:bg-[rgba(255,255,255,0.05)] transition-colors"
              title="Import Subtitles (SRT / WebVTT)"
              aria-label="Import Subtitles"
            >
              <Upload size={12} />
              <span className="hidden @[1100px]:inline">Import Subtitles</span>
            </Button>

            </div>
            <span aria-hidden="true" className="mx-1 h-5 w-px shrink-0 bg-white/10" />
            {onToggleSnap && (
              <div className="flex items-center gap-0.5" role="group" aria-label="Snap and markers">
                <Button
                  onClick={onToggleSnap}
                  variant="ghost"
                  size="icon"
                  className={`h-7 w-7 rounded-md hover:bg-[rgba(255,255,255,0.04)] ${snapEnabled ? "text-primary" : "text-[#A1A6B0]"}`}
                  title={snapEnabled ? "Snap Enabled" : "Snap Disabled"}
                  aria-label={snapEnabled ? "Snap Enabled" : "Snap Disabled"}
                  aria-pressed={!!snapEnabled}
                >
                  <Magnet size={13} className="-rotate-45" />
                </Button>
                {onAddMarker && (
                  <Button
                    onClick={onAddMarker}
                    variant="ghost"
                    size="icon"
                    className="h-7 w-7 rounded-md hover:bg-[rgba(255,255,255,0.04)] hover:text-foreground text-[#A1A6B0]"
                    title="Add Marker"
                    aria-label="Add Marker"
                  >
                    <Bookmark size={13} />
                  </Button>
                )}
              </div>
            )}
          </div>
          <div className="flex items-center justify-center justify-self-center min-w-0 gap-1.5">
            <div className="flex items-center gap-1" role="group" aria-label="Transport">
              <Button
                onClick={handleFrameBack}
                variant={"ghost"}
                size={"icon"}
                className="h-7 w-7 rounded-md hover:bg-[rgba(255,255,255,0.04)] hover:text-foreground text-[#A1A6B0]"
                title="Previous Frame (Left Arrow)"
              >
                <ChevronLeft size={14} />
              </Button>
              <Button
                // PRA-06: during native preroll the store still reads
                // paused (promotion has not dispatched SetPlaying yet), so
                // branching on `isPlaying` alone re-issued Play for a user
                // pressing pause inside the preroll window Ã¢â‚¬â€ playback
                // started anyway. A pending native play counts as playing
                // for the toggle decision (read live at click time).
                onClick={() => (isPlaying || isNativeTransportPlayPending()) ? handlePause() : handlePlay()}
                variant={"ghost"}
                size={"icon"}
                className="h-8 w-8 rounded-full bg-white/[0.08] text-white hover:bg-white/[0.14] hover:text-white"
                title={playPending && !isPlaying ? "Buffering playbackÃ¢â‚¬Â¦ press Space to cancel start" : isPlaying ? "Pause (Space)" : "Play (Space)"}
              >
                {isPlaying ? (
                  <IconPlayerPauseFilled size={14} />
                ) : playPending ? (
                  <span className="inline-flex animate-pulse">
                    <IconPlayerPlayFilled size={14} />
                  </span>
                ) : (
                  <IconPlayerPlayFilled size={14} />
                )}
              </Button>
              <Button
                onClick={handleFrameForward}
                variant={"ghost"}
                size={"icon"}
                className="h-7 w-7 rounded-md hover:bg-[rgba(255,255,255,0.04)] hover:text-foreground text-[#A1A6B0]"
                title="Next Frame (Right Arrow)"
              >
                <ChevronRight size={14} />
              </Button>
            </div>
            <div
              className="flex items-center gap-0.5 ml-1 pl-1 border-l border-[rgba(255,255,255,0.06)]" role="group" aria-label="Mark in and out"
              title="Mark In/Out sets the work-area range. Click again to clear."
            >
              <Button
                onClick={handleMarkIn}
                variant="ghost"
                size="sm"
                className={`h-7 w-7 shrink-0 font-mono text-[10px] rounded-md hover:bg-[rgba(255,255,255,0.04)] hover:text-foreground text-[#A1A6B0] ${markIn != null ? "!text-primary" : ""}`}
                title="Mark In (I) - set the work-area start to the current playhead"
              >
                [
              </Button>
              <Button
                onClick={handleMarkOut}
                variant="ghost"
                size="sm"
                className={`h-7 w-7 shrink-0 font-mono text-[10px] rounded-md hover:bg-[rgba(255,255,255,0.04)] hover:text-foreground text-[#A1A6B0] ${markOut != null ? "!text-primary" : ""}`}
                title="Mark Out (O) - set the work-area end to the current playhead"
              >
                ]
              </Button>
            </div>
            <div
              className="flex h-7 shrink-0 items-center rounded-md border border-white/[0.08] bg-white/[0.03] px-2" role="group" aria-label="Timecode"
              style={{
                alignItems: "center",
                justifyContent: "center",
                minWidth: "0px"
              }}
            >
              <LiveTimecode />
              <span className="hidden @[1100px]:inline px-0.5 text-muted-foreground">|</span>
              <div
                className="studio-timecode hidden @[1100px]:flex text-muted-foreground tabular-nums"
                style={{
                  justifyContent: "center",
                  minWidth: "50px"
                }}
              >
                {formatTimecode(computedDuration, safeFps)}
              </div>
              <LiveFrameCounter />
            </div>
          </div>

          <div className="flex shrink-0 items-center justify-end justify-self-end min-w-0">
            <ZoomControl
              zoom={engineZoom}
              onZoomChange={handleZoomChange}
              duration={computedDuration}
            />
          </div>
        </div>
      </div>

      {showAutoCaption && !isGenerating && (
        <AutoCaptionModal
          onClose={() => setShowAutoCaption(false)}
          onProceed={handleAutoCaption}
          mediaName={selectedMediaName}
          mediaType={selectedMediaType}
          hasRegion={typeof markIn === "number" && typeof markOut === "number" && markOut > markIn}
        />
      )}

      {pendingCaptionApply && !isGenerating && createPortal(
        <div
          className="fixed inset-0 z-[10060] flex items-center justify-center bg-black/60"
          role="dialog"
          aria-modal="true"
          aria-label="Review generated captions"
        >
          <div className="flex max-h-[84vh] w-[680px] max-w-[calc(100vw-32px)] flex-col overflow-hidden rounded-xl border border-border bg-sidebar shadow-2xl">
            <div className="shrink-0 border-b border-border px-5 py-4">
              <div className="text-sm font-semibold text-foreground">Review captions before applying</div>
              <div className="mt-1 text-[11px] text-muted-foreground">
                {pendingCaptionApply.preview.length} caption{pendingCaptionApply.preview.length === 1 ? "" : "s"} from {pendingCaptionApply.sourceName}.
                Nothing has changed on your timeline yet.
              </div>
            </div>
            <div className="shrink-0 px-5 py-3 text-[11px] text-muted-foreground">
              <div>Requested language: {pendingCaptionApply.requestedLanguage ? languageName(pendingCaptionApply.requestedLanguage) : "Auto-detect"}</div>
              <div className="mt-1">Detected language: {pendingCaptionApply.detectedLanguage ? languageName(pendingCaptionApply.detectedLanguage) : "Unavailable"}</div>
              {pendingCaptionApply.detectedLanguages.length > 1 && (
                <div className="mt-1">Detected in audio: {pendingCaptionApply.detectedLanguages.map(languageName).join(", ")}</div>
              )}
              {pendingCaptionApply.mixedLanguage && (
                <div className="mt-2 text-amber-300">Mixed-language or Hinglish speech detected. Review spelling before applying.</div>
              )}
              {pendingCaptionApply.speakerCount !== null && (
                <div className="mt-1">Speakers detected: {pendingCaptionApply.speakerCount}</div>
              )}
              {pendingCaptionApply.warnings.length > 0 && (
                <ul className="mt-2 max-h-20 list-disc overflow-y-auto pl-4 text-amber-300">
                  {pendingCaptionApply.warnings.map((warning) => <li key={warning}>{warning}</li>)}
                </ul>
              )}
            </div>
            <div className="min-h-0 flex-1 overflow-y-auto border-y border-border bg-black/10 px-5 py-3">
              <div className="space-y-2">
                {pendingCaptionApply.preview.slice(0, 40).map((item, index) => (
                  <div key={`${item.from}-${index}`} className="flex gap-3 rounded-md border border-border/50 bg-black/20 px-3 py-2">
                    <span className="w-24 shrink-0 font-mono text-[10px] text-muted-foreground">
                      {formatTimecode(item.from, safeFps)} â€“ {formatTimecode(item.to, safeFps)}
                    </span>
                    <span className="text-xs text-foreground">{item.text}</span>
                  </div>
                ))}
                {pendingCaptionApply.preview.length > 40 && (
                  <div className="text-[11px] text-muted-foreground">
                    Plus {pendingCaptionApply.preview.length - 40} more captions.
                  </div>
                )}
              </div>
            </div>
            <div className="flex shrink-0 items-center justify-end gap-2 px-5 py-3">
              <button
                disabled={isApplyingCaptions}
                onClick={() => setPendingCaptionApply(null)}
                className="h-9 rounded-md border border-border px-4 text-xs text-muted-foreground hover:bg-white/5 hover:text-foreground disabled:opacity-50"
              >
                Discard
              </button>
              <button
                disabled={isApplyingCaptions}
                onClick={() => void applyPendingCaptions()}
                className="h-9 rounded-md bg-primary px-4 text-xs font-medium text-primary-foreground disabled:opacity-50"
              >
                {isApplyingCaptions ? "Applyingâ€¦" : "Apply captions"}
              </button>
            </div>
          </div>
        </div>,
        document.body,
      )}

      {showModelSetup && (
        <ModelSetupDialog
          open={showModelSetup}
          onClose={() => {
            setShowModelSetup(false);
            pendingCaptionConfigRef.current = null;
          }}
          onReady={(profile) => {
            setCaptionProfile(profile);
            const config = pendingCaptionConfigRef.current;
            pendingCaptionConfigRef.current = null;
            setShowModelSetup(false);
            if (config) {
              void handleAutoCaption(config, profile).catch((e) => {
                showNotice(friendlyCaptionError(e));
              });
            }
          }}
        />
      )}

      {pendingCaptionImport && (
        <CaptionImportDialog
          pending={pendingCaptionImport}
          isImporting={isImportingCaptions}
          error={captionImportError}
          onApply={() => void applyImport()}
          onCancel={cancelImport}
        />
      )}

      {notice && !isGenerating &&
        createPortal(
          <div className="fixed bottom-6 left-1/2 z-[10070] -translate-x-1/2 rounded-lg border border-white/10 bg-[#18181F] px-4 py-2.5 text-[12px] text-white shadow-xl"
            role="status" aria-live="polite">
            {notice}
          </div>,
          document.body,
        )
      }

      {isGenerating &&
        createPortal(
          <div className="fixed inset-0 z-[10050] flex items-center justify-center bg-black/60">
          <div className="bg-sidebar border border-border rounded-lg shadow-xl w-[360px] p-6">
            <div className="flex flex-col items-center gap-4">
              {/* Spinner */}
              <div className="relative w-12 h-12">
                <div className="absolute inset-0 rounded-full border-2 border-border/30" />
                <div className="absolute inset-0 rounded-full border-2 border-primary border-t-transparent animate-spin" />
              </div>

              {/* Status Text */}
              <div className="text-center">
                <p className="text-xs font-medium text-foreground">{generationStatus}</p>
                <p className="text-[10px] text-muted-foreground mt-1">Please wait...</p>
              </div>

              {/* Progress Bar */}
              <div className="w-full space-y-1">
                <div className="flex justify-between text-[10px]">
                  <span className="text-muted-foreground">Progress</span>
                  <span className="text-primary font-medium tabular-nums">{generationProgress}%</span>
                </div>
                <div className="w-full h-1.5 bg-border/30 rounded-full overflow-hidden">
                  <div
                    className="h-full bg-primary transition-[width] duration-300 rounded-full"
                    style={{ width: `${generationProgress}%` }}
                  />
                </div>
              </div>
              <button
                onClick={() => {
                  const jobId = activeCaptionJobRef.current;
                  captionJobRef.current = null;
                  activeCaptionJobRef.current = null;
                  if (jobId) void cancelCaptionGeneration(jobId).catch((e) => showNotice(friendlyCaptionError(e)));
                }}
                className="w-full rounded-md px-3 py-2 text-[11px] text-muted-foreground hover:text-foreground border border-border/40 hover:bg-white/5 transition-colors"
              >
                Cancel generation
              </button>
            </div>
          </div>
          </div>,
          document.body
        )
      }
    </div>
  );
};

const ZoomControl = ({
  zoom,
  onZoomChange,
  duration
}: {
  zoom: number;
  onZoomChange: (zoom: number) => void;
  duration: number;
}) => {
  // Convert zoom to a slider index (0-20 range)
  // zoom = pixels per 100ms, so zoom=1 means 1000 pixels/second
  // We map this to an index for the slider
  
  const zoomIndex = Math.round((Math.log10(zoom) - Math.log10(ZOOM_MIN)) / (Math.log10(ZOOM_MAX) - Math.log10(ZOOM_MIN)) * 20);

  const handleSliderChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const idx = parseInt(e.target.value, 10);
    // Convert index back to zoom value
    const newZoom = ZOOM_MIN * Math.pow(ZOOM_MAX / ZOOM_MIN, idx / 20);
    onZoomChange(newZoom);
  };

  const handleZoomOut = () => {
    const newZoom = Math.max(ZOOM_MIN, zoom * 0.75);
    onZoomChange(newZoom);
  };

  const handleZoomIn = () => {
    const newZoom = Math.min(ZOOM_MAX, zoom * 1.5);
    onZoomChange(newZoom);
  };

  const handleZoomFit = () => {
    // Fit to duration: the canonical math lives in engine/time-scale.ts so
    // the header, the AI tool and the tests all agree.
    //   pixelsPerSecond = zoom Ã¯Â¿Â½ 100
    //   zoom = targetWidthPx / (100 Ã¯Â¿Â½ durationSeconds)
    onZoomChange(fitZoom(duration));
  };

  return (
    <div 
      className="flex items-center gap-1" 
      style={{
        color: "#E6E8ED",
        letterSpacing: "0",
        lineHeight: "24px"
      }}
    >
      <div className="flex items-center gap-1" style={{ color: "var(--pc-text-secondary)" }}>
        <Button size={"icon"} variant={"ghost"} onClick={handleZoomOut} className="h-7 w-7" title="Zoom Out">
          <ZoomOut size={13} />
        </Button>
        <div className="flex items-center gap-1" title={`Timeline zoom ${Math.round(zoom * 100)}%`}>
          <input
            type="range"
            min={0}
            max={20}
            step={1}
            value={zoomIndex}
            onChange={handleSliderChange}
            className="w-14 h-0.5 accent-primary"
            aria-label="Timeline zoom"
          />
        </div>
        <Button size={"icon"} variant={"ghost"} onClick={handleZoomIn} className="h-7 w-7" title="Zoom In">
          <ZoomIn size={13} />
        </Button>
        <Button onClick={handleZoomFit} variant={"ghost"} size={"icon"} className="h-7 w-7" title="Fit">
          <svg
            xmlns="http://www.w3.org/2000/svg"
            width="12"
            height="12"
            viewBox="0 0 24 24"
          >
            <path
              fill="currentColor"
              d="M20 8V6h-2q-.425 0-.712-.288T17 5t.288-.712T18 4h2q.825 0 1.413.588T22 6v2q0 .425-.288.713T21 9t-.712-.288T20 8M2 8V6q0-.825.588-1.412T4 4h2q.425 0 .713.288T7 5t-.288.713T6 6H4v2q0 .425-.288.713T3 9t-.712-.288T2 8m18 12h-2q-.425 0-.712-.288T17 19t.288-.712T18 18h2v-2q0-.425.288-.712T21 15t.713.288T22 16v2q0 .825-.587 1.413T20 20M4 20q-.825 0-1.412-.587T2 18v-2q0-.425.288-.712T3 15t.713.288T4 16v2h2q.425 0 .713.288T7 19t-.288.713T6 20zm2-6v-4q0-.825.588-1.412T8 8h8q.825 0 1.413.588T18 10v4q0 .825-.587 1.413T16 16H8q-.825 0-1.412-.587T6 14"
            />
          </svg>
        </Button>
      </div>
    </div>
  );
};

export default Header;
