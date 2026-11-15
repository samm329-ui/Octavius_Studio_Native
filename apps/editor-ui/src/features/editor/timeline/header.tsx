import { Button } from "@/components/ui/button";
import { LAYER_DELETE, ACTIVE_SPLIT, LAYER_CLONE, PLAYER_PAUSE, PLAYER_PLAY } from "../constants/events";
import { getCurrentTime, formatTimecode } from "../utils/time";
import { Trash, ZoomIn, ZoomOut, ChevronLeft, ChevronRight, XCircle, Scissors, Copy, Captions } from "lucide-react";
import { getNextZoomLevel, getPreviousZoomLevel } from "../utils/timeline";
import { fitZoom, ZOOM_MAX, ZOOM_MIN } from "../engine/time-scale";
import { useEffect, useState, useCallback, useRef } from "react";
import { useIsLargeScreen } from "@/hooks/use-media-query";
import { useTimelineOffsetX } from "../hooks/use-timeline-offset";
import { useEngineSelection, useEngineSelector, useEngineDispatch, useEngineZoom, useEnginePlayhead } from "../engine/engine-provider";
import { selectDuration, selectFps, selectNaturalEndMs, selectActiveClip } from "../engine/selectors";
import { deleteClips, cloneClip, setZoom, clearAll, setPlayhead, setPlaying as setEnginePlaying, setMarkIn, setMarkOut } from "../engine/commands";
import { firstSelectedClipId, guardedSplitClip } from "../engine/split-guard";
import { engineStore } from "../engine/engine-core";
import { driveNativeTransport } from "../player/native-transport-driver";
import { driveNativeAudio } from "../player/native-audio-driver";
import { loadFonts } from "../utils/fonts";
import { createTrack, nanoid, type Clip, type EditorCommand } from "../engine/engine-core";
import { addTrack, addClip, setSelection } from "../engine/commands";
import { dispatchEditorCommands } from "../bridge/dispatch-facade";
import { selectTracksByGroup } from "../engine/selectors";
import { createPortal } from "react-dom";
import AutoCaptionModal from "./auto-caption-modal";
import { confirmEditor } from "../editor-notice";
import type { AutoCaptionConfig } from "./auto-caption-modal";
import { ensureBackendRunning } from "../utils/caption-backend";
import { CAPTION_BACKEND } from "@/constants/api";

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
      className="studio-timecode font-medium text-zinc-100 tabular-nums"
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

const Header = () => {
  const engineSelection = useEngineSelection();
  const engineDispatch = useEngineDispatch();
  const engineZoom = useEngineZoom();
  const sequenceDuration = useEngineSelector(selectDuration);
  const fps = useEngineSelector(selectFps);
  const naturalEndMs = useEngineSelector(selectNaturalEndMs);
  
  const clipDuration = sequenceDuration;
  
  const isLargeScreen = useIsLargeScreen();

  // Timecode + frame counter render as isolated leaves (LiveTimecode /
  // LiveFrameCounter) — the Header root must NOT subscribe to the frame
  // clock, or the entire toolbar re-renders 30-60x/sec during playback.
  const safeFps = fps || 30;
  const safeDuration = clipDuration;
  
  // Derive playing state from engine store
  const isPlaying = useEngineSelector((s) => s.ui?.isPlaying ?? false);
  const markIn = useEngineSelector((s) => s.ui?.markIn ?? null);
  const markOut = useEngineSelector((s) => s.ui?.markOut ?? null);
  const [showAutoCaption, setShowAutoCaption] = useState(false);
  const [isGenerating, setIsGenerating] = useState(false);
  const [generationProgress, setGenerationProgress] = useState(0);
  const [generationStatus, setGenerationStatus] = useState("");
  const [selectedMediaName, setSelectedMediaName] = useState<string>("");
  const [selectedMediaType, setSelectedMediaType] = useState<"video" | "audio">("video");
  
  const computedDuration = Math.round(naturalEndMs > 0 ? naturalEndMs : sequenceDuration);

  const doActiveDelete = () => {
    if (engineSelection.length === 0) return;
    engineDispatch(deleteClips(engineSelection));
  };

  const doClearAll = () => {
    // In-app confirm (native confirm() freezes the main thread).
    void confirmEditor("Clear all tracks and clips from timeline?").then((ok) => {
      if (ok) engineDispatch(clearAll());
    });
  };

  const doActiveSplit = () => {
    const state = engineStore.getState();
    const clipId = firstSelectedClipId(engineSelection, state.clips);
    const cmd = guardedSplitClip(state.clips, clipId, getCurrentTime());
    if (cmd) engineDispatch(cmd);
  };

  const doClone = () => {
    if (engineSelection.length === 0) return;
    const clipId = engineSelection[0];
    engineDispatch(cloneClip(clipId));
  };

  const handleAutoCaption = async (config: AutoCaptionConfig) => {
    const state = engineStore.getState();
    const selection = state.ui?.selection || [];
    const clips = state.clips;

    // Find the first selected media clip (video or audio)
    let mediaClip: any = null;
    for (const clipId of selection) {
      const clip = clips[clipId];
      if (clip && (clip.type === "video" || clip.type === "audio")) {
        mediaClip = clip;
        break;
      }
    }

    // If no media clip selected, find first media clip on timeline
    if (!mediaClip) {
      for (const clip of Object.values(clips)) {
        if (clip && (clip.type === "video" || clip.type === "audio")) {
          mediaClip = clip;
          break;
        }
      }
    }

    if (!mediaClip) {
      console.error("No video or audio clip found on timeline");
      return;
    }

    // Get the file from engine store uploads — try multiple matching strategies
    const currentState = engineStore.getState();
    const uploads = currentState.uploads || [];
    const clipSrc = mediaClip.details?.src as string | undefined;
    const clipName = mediaClip.name as string | undefined;

    // 1. Match by assetId (ideal path)
    let upload = uploads.find((u: any) => u.id === mediaClip.assetId);

    // 2. Match by objectUrl (clip.details.src matches upload.objectUrl)
    if (!upload && clipSrc) {
      upload = uploads.find((u: any) => u.objectUrl === clipSrc);
    }

    // 3. Match by fileName (fallback for legacy clips)
    if (!upload && clipName) {
      upload = uploads.find((u: any) => u.fileName === clipName);
    }

    if (!upload) {
      console.error("[auto-caption] Media upload not found in uploads");
      return;
    }

    // Resolve the File object: use upload.file if available, otherwise fetch from objectUrl
    let mediaFile: File;
    if (upload.file) {
      mediaFile = upload.file;
    } else if (upload.objectUrl) {
      try {
        const response = await fetch(upload.objectUrl);
        const blob = await response.blob();
        mediaFile = new File([blob], upload.fileName, { type: blob.type || upload.contentType || "video/mp4" });
      } catch {
        console.error("Failed to fetch media file from object URL");
        return;
      }
    } else {
      console.error("Media file not available (no file or object URL)");
      return;
    }

    // Map powerLevel number to intensity string
    const intensityMap: Record<number, string> = {
      1: "light",
      2: "medium",
      3: "aggressive",
    };
    const intensity = intensityMap[config.powerLevel] || "medium";

    console.log("Auto Caption Config:", {
      wordsPerLine: config.wordsPerSentence,
      intensity: intensity,
      language: config.language,
      fileName: mediaFile.name,
    });

    setIsGenerating(true);
    setGenerationProgress(0);
    setGenerationStatus("Checking caption engine...");

    // Ensure the Python caption backend is running before proceeding
    try {
      const backend = await ensureBackendRunning();
      if (!backend.ready) {
        setGenerationStatus(backend.message);
        setTimeout(() => {
          setIsGenerating(false);
          setGenerationStatus("");
        }, 4000);
        return;
      }
    } catch (err) {
      setGenerationStatus("Failed to check caption engine.");
      setTimeout(() => {
        setIsGenerating(false);
        setGenerationStatus("");
      }, 3000);
      return;
    }

    setGenerationStatus("Uploading media...");

    try {
      const formData = new FormData();
      formData.append("file", mediaFile);
      formData.append("words_per_line", config.wordsPerSentence.toString());
      formData.append("intensity", intensity);
      formData.append("target_lang", config.language);

      // 1. POST /api/jobs
      const response = await fetch(`${CAPTION_BACKEND.BASE_URL}${CAPTION_BACKEND.JOBS}`, {
        method: "POST",
        body: formData,
      });

      if (!response.ok) {
        const errorData = await response.json().catch(() => ({}));
        throw new Error(errorData.detail || "Failed to start captioning job.");
      }

      const jobData = await response.json();
      const jobId = jobData.id;

      setGenerationStatus("Processing audio...");

      // 2. Poll job status
      let isCompleted = false;
      const pollUrl = `${CAPTION_BACKEND.BASE_URL}/api/jobs/${jobId}`;

      while (!isCompleted) {
        await new Promise((resolve) => setTimeout(resolve, 1500));

        const statusResponse = await fetch(pollUrl);
        if (!statusResponse.ok) {
          throw new Error("Failed to check job progress.");
        }

        const statusData = await statusResponse.json();
        setGenerationProgress(statusData.progress || 0);

        if (statusData.status === "completed") {
          isCompleted = true;
        } else if (statusData.status === "failed") {
          throw new Error(statusData.error || "Captioning job failed.");
        }
      }

      // 3. Fetch word-level segments
      setGenerationStatus("Retrieving segments...");
      const segmentsResponse = await fetch(`${CAPTION_BACKEND.BASE_URL}/api/jobs/${jobId}/segments`);
      if (!segmentsResponse.ok) {
        throw new Error("Failed to retrieve captions segments.");
      }

      const segmentsData = await segmentsResponse.json();
      const allWords = (segmentsData.segments || []).flatMap((seg: any) => seg.words || []);

      if (allWords.length === 0) {
        throw new Error("No words transcribed from the media file.");
      }

      setGenerationStatus("Generating captions...");

      // 4. Split words into groups based on wordsPerSentence
      const wordsPerLine = config.wordsPerSentence;
      const captionGroups: any[][] = [];
      for (let i = 0; i < allWords.length; i += wordsPerLine) {
        captionGroups.push(allWords.slice(i, i + wordsPerLine));
      }

      const fontInfo = {
        fontFamily: "Inter-Bold",
        fontUrl: "https://fonts.gstatic.com/s/inter/v13/UcCO3FwrK3iLTeHuS_fvQtMwCp50KnMw2boKoduKmMEVuFuYAZ9hiA.woff2",
        fontSize: 32,
      };

      await loadFonts([{ family: fontInfo.fontFamily, url: fontInfo.fontUrl }]);

      // Default power detection styling (matches power-word-detection template behavior)
      const defaultHighlightColor = "#A0D83E";
      const defaultWordBehavior = {
        mode: "currentWord" as const,
        activeWordColor: defaultHighlightColor,
        highlightBackground: defaultHighlightColor,
        inactiveWordOpacity: 0.4,
      };
      const defaultEffects = {
        glow: { radius: 18, color: defaultHighlightColor, intensity: 1 },
        stroke: { width: 0.06, color: "#000000" },
        blur: { amount: 2 },
      };

      // Build captions directly from word groups
      const captions = captionGroups.map((group, idx) => {
        const text = group.map((w: any) => w.word).join(" ");
        const startTime = group[0].start;
        const endTime = group[group.length - 1].end;
        const words = group.map((w: any) => ({
          word: w.word,
          start: w.start,
          end: w.end,
          is_keyword: w.is_keyword || false,
          is_power: w.is_power || false,
        }));

        return {
          id: nanoid(),
          name: "Caption",
          display: { from: startTime * 1000, to: endTime * 1000 },
          details: {
            text,
            fontSize: fontInfo.fontSize,
            fontFamily: fontInfo.fontFamily,
            fontUrl: fontInfo.fontUrl,
            textAlign: "center",
            words,
            color: "#FFFFFF",
            // Power detection styling fields
            wordBehavior: defaultWordBehavior,
            effects: defaultEffects,
            colors: { highlight: defaultHighlightColor },
          },
          metadata: {
            sourceUrl: mediaFile.name,
            words,
          },
        };
      });

      // 5. Add to subtitle track
      const currentState = engineStore.getState();
      const subtitleTracks = selectTracksByGroup("subtitle")(currentState);

      let track = subtitleTracks[0];
      const createCmds: EditorCommand[] = [];
      if (!track) {
        track = createTrack("caption", { name: "S1", order: 0 });
        createCmds.push(addTrack(track));
      }

      const clipIds: string[] = [];
      for (const captionItem of captions) {
        const id = captionItem.id || nanoid();
        const displayStart = typeof captionItem.display?.from === "number" ? captionItem.display.from : mediaClip.display.from;
        const displayEnd = typeof captionItem.display?.to === "number" ? captionItem.display.to : displayStart + 2000;

        const clip: Clip = {
          id,
          type: "caption",
          trackId: track.id,
          name: captionItem.name || "Caption",
          display: { from: displayStart, to: displayEnd },
          trim: { from: 0, to: displayEnd - displayStart },
          transform: {
            x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1,
            flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5,
          },
          details: {
            ...captionItem.details,
            appearedColor: "#FFFFFF",
            activeColor: "#A0D83E",
            activeFillColor: "transparent",
            color: "#FFFFFF",
            borderColor: "#000000",
            borderWidth: 2,
          },
          appliedEffects: [],
          effectIds: [],
          keyframeIds: [],
          metadata: {
            ...captionItem.metadata,
            words: captionItem.details.words,
          },
        };
        createCmds.push(addClip(clip, track.id));
        clipIds.push(id);
      }

      // One caption-generation gesture, one ordered native batch: the Rust
      // reducer declines an ADD_CLIP whose lane does not exist yet, and a
      // direct engineStore write never reached Rust at all (native preview
      // rendered no captions while the timeline showed them).
      void dispatchEditorCommands(createCmds);
      engineDispatch(setSelection(clipIds));
      setGenerationStatus("Captions added successfully!");
      setGenerationProgress(100);

      setTimeout(() => {
        setIsGenerating(false);
        setGenerationStatus("");
        setGenerationProgress(0);
      }, 1500);

    } catch (err: any) {
      console.error("Auto Caption failed:", err);
      setGenerationStatus(err.message || "Failed to generate captions");
      setTimeout(() => {
        setIsGenerating(false);
        setGenerationStatus("");
        setGenerationProgress(0);
      }, 3000);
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
    engineDispatch(setEnginePlaying(true), { skipHistory: true });
    // W7.1 � make the Rust engine the transport authority when in the native
    // shell. Additive: the web play path above still drives the player element
    // for pixels; this additionally puts the native clock in charge so the
    // execution readout can prove `timeline.transport` is native.
    //
    // Phase 9 � the native audio sink rides the SAME intent. Both legs are
    // required: `installNativeAudioDriver` only arms the driver, and nothing
    // subscribes to the transport, so a Play that drives only the clock starts
    // the native video with NO native audio. Space (use-timeline-events) and the
    // preview transport already pair them; the header's own buttons did not.
    driveNativeTransport({ type: "play" });
    driveNativeAudio({ type: "play" });
  };

  const handlePause = () => {
    engineDispatch(setEnginePlaying(false), { skipHistory: true });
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
    engineDispatch(setPlayhead(newMs));
    // Symmetry with `handleFrameForward` below: a frame step moves the playhead,
    // so BOTH the native clock and the native sink must follow. Stepping back
    // drove neither, so in the shell it moved only the web player � the native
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
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) {
        return;
      }

      const key = e.key;

      switch (key) {
        case "ArrowLeft":
          e.preventDefault();
          handleFrameBack();
          break;
        case "ArrowRight":
          e.preventDefault();
          handleFrameForward();
          break;
        case " ":
          e.preventDefault();
          if (isPlaying) {
            handlePause();
          } else {
            handlePlay();
          }
          break;
        case "i":
        case "I":
          e.preventDefault();
          handleMarkIn();
          break;
        case "o":
        case "O":
          e.preventDefault();
          handleMarkOut();
          break;
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [handleFrameBack, handleFrameForward, handlePlay, handlePause, handleMarkIn, handleMarkOut, safeFps, isPlaying]);

  // Mark In/Out loop for the live Remotion path.
  // The cached <video> path handles this inside useCachedPlayheadAdvance.
  // This subscriber covers the live Remotion player: when playhead
  // reaches markOut, seek the Remotion player back to markIn and
  // dispatch the playhead — keep playing (loop).
  useEffect(() => {
    if (markOut == null) return;
    const unsub = engineStore.subscribe(() => {
      const ui = engineStore.getState().ui;
      if (!ui?.isPlaying) return;
      const ph = ui.playheadTime || 0;
      const updatedOut = ui.markOut;
      const updatedIn = ui.markIn ?? null;
      if (updatedOut != null && ph >= updatedOut && updatedIn != null) {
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
        height: "50px",
        flex: "none",
        width: "100%",
        minWidth: "0"
      }}
    >
      <div
        className="flex h-full w-full items-center"
        style={{
          color: "#E6E6EC",
          letterSpacing: "0",
          lineHeight: "24px"
        }}
      >
        {/* Three horizontally aligned functional groups — flex groups negotiate width, no absolute positioning */}
        <div
          className="flex h-full w-full min-w-0 items-center gap-2 px-2"
        >
          <div className="flex items-center gap-0.5 px-0.5 shrink-0 min-w-0">
            <Button
              onClick={doClearAll}
              variant={"outline"}
              size={"sm"}
              className="flex items-center justify-center px-2 h-7 text-muted-foreground hover:text-foreground border border-[#34343E] bg-[#202027] hover:bg-[#292932] hover:border-[#3F3F4B] transition-colors"
              title="Clear timeline"
              aria-label="Clear timeline"
            >
              <XCircle size={13} />
            </Button>

            <Button
              disabled={!engineSelection.length}
              onClick={doActiveDelete}
              title="Delete selected clip (Del)"
              variant={"outline"}
              size={"sm"}
              className="flex items-center gap-1 px-2 h-7 text-[11px] font-medium border border-[#34343E] bg-[#202027] hover:bg-[#292932] hover:border-[#3F3F4B] transition-colors"
            >
              <Trash size={11} />
              <span className="hidden @[1100px]:block">Delete</span>
            </Button>

            <Button
              disabled={!engineSelection.length}
              onClick={doActiveSplit}
              title="Split at Playhead (S)"
              variant={"outline"}
              size={"sm"}
              className="flex items-center gap-1 px-2 h-7 text-[11px] font-medium border border-[#34343E] bg-[#202027] hover:bg-[#292932] hover:border-[#3F3F4B] transition-colors"
            >
              <Scissors size={11} />
              <span className="hidden @[1100px]:block">Split at Playhead</span>
            </Button>

            <Button
              disabled={!engineSelection.length}
              onClick={doClone}
              title="Duplicate selected clip"
              variant={"outline"}
              size={"sm"}
              className="flex items-center gap-1 px-2 h-7 text-[11px] font-medium border border-[#34343E] bg-[#202027] hover:bg-[#292932] hover:border-[#3F3F4B] transition-colors"
            >
              <Copy size={11} />
              <span className="hidden @[1100px]:block">Duplicate</span>
            </Button>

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
              className="flex items-center gap-1 px-2 h-7 text-[11px] font-medium border border-[#34343E] bg-[#202027] hover:bg-[#292932] hover:border-[#3F3F4B] transition-colors"
              title="Generate Captions"
              aria-label="Generate Captions"
            >
              <Captions size={12} />
              <span className="hidden @[1100px]:inline">Generate Captions</span>
            </Button>
          </div>
          <div className="flex items-center justify-center flex-1 min-w-0 gap-0.5">
            <div className="flex items-center gap-1">
              <Button
                onClick={handleFrameBack}
                variant={"ghost"}
                size={"icon"}
                className="h-7 w-7 rounded-md hover:bg-[rgba(255,255,255,0.04)] hover:text-foreground text-[#9A9AA3]"
                title="Previous Frame (Left Arrow)"
              >
                <ChevronLeft size={14} />
              </Button>
              <Button
                onClick={() => isPlaying ? handlePause() : handlePlay()}
                variant={"ghost"}
                size={"icon"}
                className="h-7 w-7 rounded-md hover:bg-[rgba(255,255,255,0.04)] hover:text-foreground text-[#9A9AA3]"
                title={isPlaying ? "Pause (Space)" : "Play (Space)"}
              >
                {isPlaying ? (
                  <IconPlayerPauseFilled size={14} />
                ) : (
                  <IconPlayerPlayFilled size={14} />
                )}
              </Button>
              <Button
                onClick={handleFrameForward}
                variant={"ghost"}
                size={"icon"}
                className="h-7 w-7 rounded-md hover:bg-[rgba(255,255,255,0.04)] hover:text-foreground text-[#9A9AA3]"
                title="Next Frame (Right Arrow)"
              >
                <ChevronRight size={14} />
              </Button>
            </div>
            <div
              className="flex items-center gap-0.5 ml-1 pl-1 border-l border-[rgba(255,255,255,0.06)]"
              title="Mark In/Out sets the work-area range. Click again to clear."
            >
              <Button
                onClick={handleMarkIn}
                variant="ghost"
                size="sm"
                className={`h-7 w-7 shrink-0 font-mono text-[10px] rounded-md hover:bg-[rgba(255,255,255,0.04)] hover:text-foreground text-[#9A9AA3] ${markIn != null ? "!text-white" : ""}`}
                title="Mark In (I) - set the work-area start to the current playhead"
              >
                [
              </Button>
              <Button
                onClick={handleMarkOut}
                variant="ghost"
                size="sm"
                className={`h-7 w-7 shrink-0 font-mono text-[10px] rounded-md hover:bg-[rgba(255,255,255,0.04)] hover:text-foreground text-[#9A9AA3] ${markOut != null ? "!text-white" : ""}`}
                title="Mark Out (O) - set the work-area end to the current playhead"
              >
                ]
              </Button>
            </div>
            <div
              className="text-xs font-light flex ml-2 shrink-0"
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

          <div className="flex shrink-0 items-center justify-end min-w-0">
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
        />
      )}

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
    //   pixelsPerSecond = zoom � 100
    //   zoom = targetWidthPx / (100 � durationSeconds)
    onZoomChange(fitZoom(duration));
  };

  return (
    <div 
      className="flex items-center gap-1" 
      style={{
        color: "#E6E6EC",
        letterSpacing: "0",
        lineHeight: "24px"
      }}
    >
      <div className="flex items-center gap-1" style={{ color: "var(--pc-text-secondary)" }}>
        <Button size={"icon"} variant={"ghost"} onClick={handleZoomOut} className="h-6 w-6" title="Zoom Out">
          <ZoomOut size={12} />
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
        <Button size={"icon"} variant={"ghost"} onClick={handleZoomIn} className="h-6 w-6" title="Zoom In">
          <ZoomIn size={12} />
        </Button>
        <Button onClick={handleZoomFit} variant={"ghost"} size={"icon"} className="h-6 w-6" title="Fit">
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
