"use client";

import { useState, useCallback, useRef, useEffect, useLayoutEffect } from "react";
import { createPortal } from "react-dom";
import { MEDIA_ACCEPT } from "@/features/editor/media/detect/accept";
import { useUploadStore, addFileToTimeline, addVideoWithAudioExtraction, type UploadedFile, handleFileUpload } from "@/store/upload-store";
import { useEngineSelector } from "./engine/engine-provider";
import { setVolume } from "./engine/commands";
import { selectSelectedClips, selectAudibleVolumeTargets } from "./engine/selectors";
import {
  Video as VideoIcon,
  Image as ImageIcon,
  Music,
  Upload,
  Type,
  CaptionsIcon,
  Volume2,
  Volume1,
  VolumeX,
  AudioWaveform,
  Diamond,
  Camera,
  X,
} from "lucide-react";
import { cn } from "@/lib/utils";
import { engineStore, createTrack, type Clip, type EditorCommand } from "./engine/engine-core";
import { dispatchEditorCommand, dispatchEditorCommands } from "./bridge/dispatch-facade";
import { nativeContentRouter } from "./bridge/native-content-driver";
import { DEFAULT_CAPTION_SCALE } from "./constants/constants";
import { addTrack, addClip, selectClip } from "./engine/commands";
import { selectOrderedTracks } from "./engine/selectors";
import { nanoid } from "nanoid";

// ─── Volume automation slider ────────────────────────────────────────────────
// The Volume button in this toolbar is the entry point; the vertical control
// rises out of it (bottom edge anchored to the button's top edge, centered on
// the button). It is NOT an independent volume state: its vertex is purely the
// visual representation of the shared clip volume parameter (details.volume,
// percent 0–200, 100 = unity) that the Effect Controls → Audio → Volume row
// edits. Both views read/write the same field, so they stay in sync live.
const VOLUME_RANGE = 200; // percent — same range as Effect Controls
const VOLUME_TRACK_H = 96; // px

function VolumeSlider({
  value,
  mixed,
  onDragStart,
  onChange,
  onDragEnd,
}: {
  /** Shared parameter value (percent 0–200) while not dragging. */
  value: number;
  /** True when selected clips carry different volumes. */
  mixed: boolean;
  onDragStart: () => void;
  /** Coalesced commit — parent dispatches setVolume here. */
  onChange: (v: number) => void;
  onDragEnd: () => void;
}) {
  const trackRef = useRef<HTMLDivElement>(null);
  const [dragValue, setDragValue] = useState<number | null>(null);
  const pendingRef = useRef<number | null>(null);
  const rafRef = useRef<number | null>(null);
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;

  // While dragging, the vertex follows the pointer 1:1 (local state); when
  // idle it mirrors the shared parameter, so Effect Controls edits move it.
  const effective = dragValue ?? value;
  const pct = Math.max(0, Math.min(100, (effective / VOLUME_RANGE) * 100));

  const valueFromPointer = useCallback((clientY: number): number => {
    const rect = trackRef.current?.getBoundingClientRect();
    if (!rect || rect.height === 0) return value;
    // Y decreases → volume increases (spec §3).
    const normalized = 1 - (clientY - rect.top) / rect.height;
    return Math.round(Math.max(0, Math.min(1, normalized)) * VOLUME_RANGE);
  }, [value]);

  const scheduleChange = useCallback((v: number) => {
    pendingRef.current = v;
    if (rafRef.current == null) {
      rafRef.current = requestAnimationFrame(() => {
        rafRef.current = null;
        const pending = pendingRef.current;
        pendingRef.current = null;
        if (pending != null) onChangeRef.current(pending);
      });
    }
  }, []);

  const flushPending = useCallback(() => {
    if (rafRef.current != null) {
      cancelAnimationFrame(rafRef.current);
      rafRef.current = null;
    }
    const pending = pendingRef.current;
    pendingRef.current = null;
    if (pending != null) onChangeRef.current(pending);
  }, []);

  const handlePointerDown = useCallback((e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    // Pointer capture keeps the gesture alive if the pointer strays off the
    // track mid-drag (spec §9).
    e.currentTarget.setPointerCapture(e.pointerId);
    onDragStart();
    const v = valueFromPointer(e.clientY);
    setDragValue(v);
    scheduleChange(v);
  }, [onDragStart, valueFromPointer, scheduleChange]);

  const handlePointerMove = useCallback((e: React.PointerEvent<HTMLDivElement>) => {
    if (dragValue == null) return;
    e.stopPropagation();
    const v = valueFromPointer(e.clientY);
    setDragValue(v);
    scheduleChange(v);
  }, [dragValue, valueFromPointer, scheduleChange]);

  const handlePointerEnd = useCallback((e: React.PointerEvent<HTMLDivElement>) => {
    if (dragValue == null) return;
    e.stopPropagation();
    try { e.currentTarget.releasePointerCapture(e.pointerId); } catch { /* already released */ }
    flushPending();
    setDragValue(null);
    onDragEnd();
  }, [dragValue, flushPending, onDragEnd]);

  const handleKeyDown = useCallback((e: React.KeyboardEvent) => {
    const step = e.shiftKey ? 10 : 1;
    let next: number | null = null;
    if (e.key === "ArrowUp") next = Math.min(VOLUME_RANGE, effective + step);
    else if (e.key === "ArrowDown") next = Math.max(0, effective - step);
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = VOLUME_RANGE;
    if (next == null) return;
    e.preventDefault();
    e.stopPropagation();
    onChange(next);
  }, [effective, onChange]);

  return (
    <div
      data-volume-popover
      role="slider"
      aria-label="Clip volume"
      aria-valuemin={0}
      aria-valuemax={VOLUME_RANGE}
      aria-valuenow={effective}
      aria-valuetext={`${effective}%`}
      tabIndex={0}
      className="flex flex-col items-center select-none outline-none"
      style={{ width: 28, paddingTop: 26, paddingBottom: 8, touchAction: "none", cursor: "ns-resize" }}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerEnd}
      onPointerCancel={handlePointerEnd}
      onKeyDown={handleKeyDown}
    >
      {/* Value bubble — visible while dragging or when selected clips disagree */}
      <div
        className="mb-1.5 px-1.5 py-0.5 rounded-md text-[10px] font-mono tabular-nums transition-opacity duration-150 pointer-events-none"
        style={{
          background: "#15151B",
          border: "1px solid rgba(255,255,255,0.09)",
          color: "#F2F0F5",
          opacity: dragValue != null || mixed ? 1 : 0,
        }}
      >
        {dragValue != null ? `${dragValue}%` : mixed ? "mix" : ""}
      </div>

      {/* Track — thin vertical line rising out of the Volume button */}
      <div
        ref={trackRef}
        className="relative w-[3px] rounded-full"
        style={{ height: VOLUME_TRACK_H, background: "rgba(255,255,255,0.12)" }}
      >
        {/* Fill from the bottom — louder is higher (spec §19) */}
        <div
          className="absolute bottom-0 left-0 right-0 rounded-full"
          style={{
            height: `${pct}%`,
            background: "var(--pc-accent)",
          }}
        />
        {/* 100% (unity) reference tick */}
        <div
          className="absolute left-1/2 -translate-x-1/2 w-[9px] h-px"
          style={{ bottom: "50%", background: "rgba(255,255,255,0.28)" }}
        />
        {/* Vertex — the volume control point (white circular handle) */}
        <div
          className="absolute left-1/2 rounded-full pointer-events-none"
          style={{
            width: 12,
            height: 12,
            bottom: `calc(${pct}% - 6px)`,
            transform: "translateX(-50%)",
            background: "#F2F0F5",
            border: "1px solid rgba(0,0,0,0.45)",
            boxShadow: dragValue != null
              ? "0 0 0 3px rgba(167,139,250,0.22), 0 1px 4px rgba(0,0,0,0.5)"
              : "0 1px 4px rgba(0,0,0,0.5)",
            transition: dragValue != null ? "none" : "bottom 120ms ease-out, box-shadow 150ms ease",
          }}
        />
      </div>
    </div>
  );
}

interface ToolButtonProps {
  icon: React.ReactNode;
  label: string;
  onClick: (e: React.MouseEvent) => void;
  onDoubleClick?: (e: React.MouseEvent) => void;
  isActive?: boolean;
}

function ToolButton({ icon, label, onClick, onDoubleClick, isActive }: ToolButtonProps) {
  return (
    <button
      onClick={onClick}
      onDoubleClick={onDoubleClick}
      className={cn(
        "flex items-center justify-center flex-none h-8 w-8 cursor-pointer rounded-lg border border-[rgba(255,255,255,0.06)] bg-[#1B1B22] text-[#9A9AA3] transition-[color,background-color,border-color] duration-200 shrink-0 hover:bg-[#25252D] hover:text-foreground",
        isActive
          ? "!bg-[#292932] !text-foreground !border-[rgba(167,139,250,0.4)]"
          : ""
      )}
      title={label}
    >
      {icon}
    </button>
  );
}



function MediaToolbar() {
  const [openDropdown, setOpenDropdown] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const { uploads } = useUploadStore();
  const [videoThumbnails, setVideoThumbnails] = useState<Record<string, string>>({});
  const [waveformMeterVisible, setWaveformMeterVisible] = useState(false);
  const [keyframeEditorVisible, setKeyframeEditorVisible] = useState(false);
  // Keep the toggle in sync when the strip is closed from inside itself
  // (its X button dispatches the same window event).
  useEffect(() => {
    const h = (e: Event) => setKeyframeEditorVisible(!!(e as CustomEvent).detail);
    window.addEventListener("timeline-keyframe-editor-toggle", h);
    return () => window.removeEventListener("timeline-keyframe-editor-toggle", h);
  }, []);
  const volumeBtnRef = useRef<HTMLDivElement>(null);
  const [volumeAnchor, setVolumeAnchor] = useState<{ x: number; y: number } | null>(null);
  const lastNonZeroVolumeRef = useRef(100);
  const selectedClips = useEngineSelector(selectSelectedClips);
  // For the volume control, extraction-muted videos (volume 0 + linked
  // extracted audio companion) are NOT real sources — redirect to the
  // companion so the slider reads/writes only audible audio.
  // Compute the targets and their ids in ONE selector pass (each store
  // notification used to re-run selectAudibleVolumeTargets twice).
  const { ids: volumeTargetIds, targets: volumeTargets } = useEngineSelector((p) => {
    const ids = selectAudibleVolumeTargets(p);
    const clips = (p as unknown as { clips?: Record<string, Clip> }).clips ?? {};
    return {
      ids,
      targets: ids.map((id) => clips[id]).filter((c): c is Clip => !!c),
    };
  });
  // Keep the original filter for the "no clip selected" empty state
  const hasVolumeClips = selectedClips.some((c) => c.type === "video" || c.type === "audio");
  const currentVolume = volumeTargets.length > 0 ? ((volumeTargets[0].details?.volume as number) ?? 100) : 100;
  const allVolumesEqual = volumeTargets.length > 0 && volumeTargets.every((c) => ((c.details?.volume as number) ?? 100) === currentVolume);
  if (currentVolume > 0) lastNonZeroVolumeRef.current = currentVolume;

  const handleVolumeChange = useCallback((v: number) => {
    const clamped = Math.max(0, Math.min(200, Math.round(v)));
    const targets = selectAudibleVolumeTargets(engineStore.getState() as unknown as Parameters<typeof selectAudibleVolumeTargets>[0]);
    const ids = targets.length > 0 ? targets : volumeTargetIds;
    for (const cid of ids) {
      void dispatchEditorCommand(setVolume(cid, clamped));
    }
  }, [volumeTargetIds]);

  // One vertical drag gesture = one undo entry.
  const volumeBatchOpenRef = useRef(false);
  const handleVolumeDragStart = useCallback(() => {
    engineStore.beginBatch();
    volumeBatchOpenRef.current = true;
    void nativeContentRouter.batchBegin().catch((error) => {
      console.error("[media-toolbar] could not begin native volume batch", error);
    });
  }, []);
  const handleVolumeDragEnd = useCallback(() => {
    engineStore.endBatch("Volume");
    volumeBatchOpenRef.current = false;
    void nativeContentRouter.batchEnd().catch((error) => {
      console.error("[media-toolbar] could not end native volume batch", error);
    });
  }, []);

  // If the slider unmounts mid-drag (e.g. an outside click closes it while a
  // pointer gesture is active), close the batch so history never stays open.
  useEffect(() => {
    if (openDropdown === "volume") return;
    if (volumeBatchOpenRef.current) {
      engineStore.endBatch("Volume");
      volumeBatchOpenRef.current = false;
    }
  }, [openDropdown]);

  const toggleWaveformMeter = useCallback((visible: boolean) => {
    setWaveformMeterVisible(visible);
    window.dispatchEvent(new CustomEvent("timeline-waveform-toggle", { detail: visible }));
  }, []);

  const toggleKeyframeEditor = useCallback((visible: boolean) => {
    setKeyframeEditorVisible(visible);
    window.dispatchEvent(new CustomEvent("timeline-keyframe-editor-toggle", { detail: visible }));
    if (visible) setOpenDropdown(null);
  }, []);

  // Anchor the vertical slider to the Volume button (bottom edge at the
  // button's top edge, centered on it — spec §8) and keep it attached while
  // the toolbar scrolls or the window resizes.
  useLayoutEffect(() => {
    if (openDropdown !== "volume") { setVolumeAnchor(null); return; }
    const update = () => {
      const el = volumeBtnRef.current;
      if (!el) return;
      const rect = el.getBoundingClientRect();
      setVolumeAnchor({ x: rect.left + rect.width / 2, y: rect.top });
    };
    update();
    window.addEventListener("resize", update);
    window.addEventListener("scroll", update, true);
    return () => {
      window.removeEventListener("resize", update);
      window.removeEventListener("scroll", update, true);
    };
  }, [openDropdown]);

  // Close popovers on outside click â€” for waveform, just close the info popover, meter stays
  useEffect(() => {
    if (openDropdown !== "volume" && openDropdown !== "waveform") return;
    const onDown = (e: MouseEvent) => {
      const target = e.target as HTMLElement;
      if (target.closest("[data-volume-popover]") || target.closest("[data-toolbar-popover]")) return;
      setOpenDropdown(null);
    };
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [openDropdown]);

  const extractVideoThumbnail = useCallback((file: File): Promise<string> => {
    return new Promise((resolve) => {
      const video = document.createElement("video");
      video.src = URL.createObjectURL(file);
      video.currentTime = 1;
      video.muted = true;
      video.playsInline = true;
      video.onloadeddata = () => {
        const canvas = document.createElement("canvas");
        canvas.width = video.videoWidth;
        canvas.height = video.videoHeight;
        const ctx = canvas.getContext("2d");
        ctx?.drawImage(video, 0, 0, canvas.width, canvas.height);
        resolve(canvas.toDataURL("image/png"));
      };
      video.onerror = () => resolve("");
    });
  }, []);

  const handleFileSelect = useCallback(async (e: React.ChangeEvent<HTMLInputElement>) => {
    if (e.target.files && e.target.files.length > 0) {
      const files = Array.from(e.target.files);
      await handleFileUpload(files);
    }
    if (fileInputRef.current) {
      fileInputRef.current.value = "";
    }
  }, []);

  const handleAddText = () => {
    const state = engineStore.getState();
    const ordered = selectOrderedTracks(state);
    const textTracks = ordered.filter(t => t.type === "text");
    
    let track;
    let startMs = 0;
    let createdTrack = false;
    
    if (textTracks.length > 0) {
      let bestTrack = textTracks[0];
      let maxEndMs = 0;
      
      for (const t of textTracks) {
        const trackClips = Object.values(state.clips).filter(c => c?.trackId === t.id);
        if (trackClips.length > 0) {
          const lastEnd = Math.max(...trackClips.map(c => c.display.to));
          if (lastEnd > maxEndMs) {
            maxEndMs = lastEnd;
            bestTrack = t;
          }
        } else if (maxEndMs === 0) {
          bestTrack = t;
        }
      }
      
      track = bestTrack;
      const trackClips = Object.values(state.clips).filter(c => c?.trackId === track!.id);
      startMs = trackClips.length > 0 ? Math.max(...trackClips.map(c => c.display.to)) : 0;
    } else {
      track = createTrack("text", { name: "T1", order: ordered.length });
      createdTrack = true;
    }
    
    const clipId = nanoid();
    const clip: Clip = {
      id: clipId, trackId: track.id, type: "text", name: "Text",
      display: { from: startMs, to: startMs + 5000 },
      trim: { from: 0, to: 5000 },
      transform: { x: 0, y: 0, scaleX: DEFAULT_CAPTION_SCALE, scaleY: DEFAULT_CAPTION_SCALE, rotate: 0, opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5 },
      details: { text: "New Text", fontSize: 80, color: "#ffffff", fontFamily: "Inter", textAlign: "center" },
      appliedEffects: [], effectIds: [], keyframeIds: [],
    };
    // Track + clip cross the native boundary together, in order: the Rust
    // reducer declines an ADD_CLIP whose lane does not exist yet, and a direct
    // engineStore write never reached Rust at all — which is why the native
    // preview rendered text=0 while the timeline showed the clip.
    const createCmds: EditorCommand[] = createdTrack ? [addTrack(track)] : [];
    createCmds.push(addClip(clip, track.id));
    void dispatchEditorCommands(createCmds);
    void dispatchEditorCommand(selectClip(clipId));
  };

  const handleAddCaption = () => {
    const state = engineStore.getState();
    const ordered = selectOrderedTracks(state);
    const captionTracks = ordered.filter(t => t.type === "caption");
    
    let track;
    let startMs = 0;
    let createdTrack = false;
    
    if (captionTracks.length > 0) {
      let bestTrack = captionTracks[0];
      let maxEndMs = 0;
      
      for (const t of captionTracks) {
        const trackClips = Object.values(state.clips).filter(c => c?.trackId === t.id);
        if (trackClips.length > 0) {
          const lastEnd = Math.max(...trackClips.map(c => c.display.to));
          if (lastEnd > maxEndMs) {
            maxEndMs = lastEnd;
            bestTrack = t;
          }
        } else if (maxEndMs === 0) {
          bestTrack = t;
        }
      }
      
      track = bestTrack;
      const trackClips = Object.values(state.clips).filter(c => c?.trackId === track!.id);
      startMs = trackClips.length > 0 ? Math.max(...trackClips.map(c => c.display.to)) : 0;
    } else {
      track = createTrack("caption", { name: "S1", order: ordered.length });
      createdTrack = true;
    }
    
    const clipId = nanoid();
    const clip: Clip = {
      id: clipId, trackId: track.id, type: "caption", name: "Caption",
      display: { from: startMs, to: startMs + 5000 },
      trim: { from: 0, to: 5000 },
      transform: { x: 0, y: 0, scaleX: DEFAULT_CAPTION_SCALE, scaleY: DEFAULT_CAPTION_SCALE, rotate: 0, opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5 },
      details: { text: "Caption", fontSize: 60, color: "#ffffff", textAlign: "center", scaleX: DEFAULT_CAPTION_SCALE, scaleY: DEFAULT_CAPTION_SCALE },
      appliedEffects: [], effectIds: [], keyframeIds: [],
    };
    // Same rule as handleAddText: one gesture, one ordered native batch.
    const createCmds: EditorCommand[] = createdTrack ? [addTrack(track)] : [];
    createCmds.push(addClip(clip, track.id));
    void dispatchEditorCommands(createCmds);
    void dispatchEditorCommand(selectClip(clipId));
  };

  const videoUploads = uploads.filter((u) => u.type === "video");
  const imageUploads = uploads.filter((u) => u.type === "image");
  const audioUploads = uploads.filter((u) => u.type === "audio");

  return (
    <div className="flex w-full">
      <input
        type="file"
        accept={MEDIA_ACCEPT}
        multiple
        onChange={handleFileSelect}
        className="hidden"
        id="media-toolbar-file-input"
        ref={fileInputRef}
      />
      
      <div 
        className="relative flex items-center gap-2 py-2 px-2 bg-[#0d0e0f]/95 border-b border-border/30 w-full"
        onClick={() => openDropdown && setOpenDropdown(null)}
      >
        <div className="overflow-x-auto scrollbar-hidden! flex-1 min-w-0 flex items-center">
          <div className="flex items-center gap-2 w-fit mx-auto px-4">
            <ToolButton
              icon={<Upload className="w-3.5 h-3.5" />}
              label="Upload Media"
              onClick={() => fileInputRef.current?.click()}
            />
            
            <ToolButton
              icon={<Type className="w-3.5 h-3.5" />}
              label="Text"
              onClick={handleAddText}
            />
            
            <div className="relative">
              <ToolButton
                icon={<VideoIcon className="w-3.5 h-3.5" />}
                label="Videos"
                onClick={() => setOpenDropdown(openDropdown === "videos" ? null : "videos")}
                isActive={openDropdown === "videos"}
              />
              {openDropdown === "videos" && (
                <div className="absolute top-full left-1/2 -translate-x-1/2 mt-1 w-56 bg-card border rounded-md shadow-lg z-50 p-2" onClick={(e) => e.stopPropagation()}>
                  <div className="flex justify-between items-center mb-2 pb-2 border-b">
                    <span className="text-sm font-medium">Videos</span>
                    <button onClick={() => setOpenDropdown(null)} className="p-1 hover:bg-muted rounded"><X className="w-4 h-4" /></button>
                  </div>
                  {videoUploads.length === 0 ? (
                    <div className="text-center py-4 text-muted-foreground text-sm">
                      No videos uploaded
                    </div>
                  ) : (
                    <div className="space-y-1 max-h-48 overflow-y-auto">
                      {videoUploads.map((video) => (
                        <button
                          key={video.id}
                          onClick={() => { addVideoWithAudioExtraction(video); setOpenDropdown(null); }}
                          className="w-full flex items-center gap-2 p-2 rounded hover:bg-muted text-left"
                        >
                          <VideoIcon className="w-4 h-4 shrink-0" />
                          <span className="text-sm truncate">{video.fileName}</span>
                        </button>
                      ))}
                    </div>
                  )}
                  <button
                    onClick={() => { fileInputRef.current?.click(); setOpenDropdown(null); }}
                    className="w-full mt-2 flex items-center justify-center gap-2 p-2 rounded bg-primary text-primary-foreground text-sm hover:bg-primary/90"
                  >
                    <Upload className="w-4 h-4" />
                    Upload Video
                  </button>
                </div>
              )}
            </div>
            
            <ToolButton
              icon={<CaptionsIcon className="w-3.5 h-3.5" />}
              label="Captions"
              onClick={handleAddCaption}
            />
            
            <div className="relative">
              <ToolButton
                icon={<ImageIcon className="w-3.5 h-3.5" />}
                label="Images"
                onClick={() => setOpenDropdown(openDropdown === "images" ? null : "images")}
                isActive={openDropdown === "images"}
              />
              {openDropdown === "images" && (
                <div className="absolute top-full left-1/2 -translate-x-1/2 mt-1 w-56 bg-card border rounded-md shadow-lg z-50 p-2" onClick={(e) => e.stopPropagation()}>
                  <div className="flex justify-between items-center mb-2 pb-2 border-b">
                    <span className="text-sm font-medium">Images</span>
                    <button onClick={() => setOpenDropdown(null)} className="p-1 hover:bg-muted rounded"><X className="w-4 h-4" /></button>
                  </div>
                  {imageUploads.length === 0 ? (
                    <div className="text-center py-4 text-muted-foreground text-sm">
                      No images uploaded
                    </div>
                  ) : (
                    <div className="grid grid-cols-3 gap-2 max-h-48 overflow-y-auto">
                      {imageUploads.map((image) => (
                        <button
                          key={image.id}
                          onClick={async () => { await addFileToTimeline(image); setOpenDropdown(null); }}
                          className="aspect-square rounded overflow-hidden hover:ring-2 hover:ring-primary"
                        >
                          <img src={image.objectUrl} alt={image.fileName} className="w-full h-full object-cover" />
                        </button>
                      ))}
                    </div>
                  )}
                  <button
                    onClick={() => { fileInputRef.current?.click(); setOpenDropdown(null); }}
                    className="w-full mt-2 flex items-center justify-center gap-2 p-2 rounded bg-primary text-primary-foreground text-sm hover:bg-primary/90"
                  >
                    <Upload className="w-4 h-4" />
                    Upload Image
                  </button>
                </div>
              )}
            </div>
            
            <div className="relative">
              <ToolButton
                icon={<Music className="w-3.5 h-3.5" />}
                label="Audio"
                onClick={() => setOpenDropdown(openDropdown === "audios" ? null : "audios")}
                isActive={openDropdown === "audios"}
              />
              {openDropdown === "audios" && (
                <div className="absolute top-full left-1/2 -translate-x-1/2 mt-1 w-56 bg-card border rounded-md shadow-lg z-50 p-2" onClick={(e) => e.stopPropagation()}>
                  <div className="flex justify-between items-center mb-2 pb-2 border-b">
                    <span className="text-sm font-medium">Audio</span>
                    <button onClick={() => setOpenDropdown(null)} className="p-1 hover:bg-muted rounded"><X className="w-4 h-4" /></button>
                  </div>
                  {audioUploads.length === 0 ? (
                    <div className="text-center py-4 text-muted-foreground text-sm">
                      No audio uploaded
                    </div>
                  ) : (
                    <div className="space-y-1 max-h-48 overflow-y-auto">
                      {audioUploads.map((audio) => (
                        <button
                          key={audio.id}
                          onClick={async () => { await addFileToTimeline(audio); setOpenDropdown(null); }}
                          className="w-full flex items-center gap-2 p-2 rounded hover:bg-muted text-left"
                        >
                          <Music className="w-4 h-4 shrink-0" />
                          <span className="text-sm truncate">{audio.fileName}</span>
                        </button>
                      ))}
                    </div>
                  )}
                  <button
                    onClick={() => { fileInputRef.current?.click(); setOpenDropdown(null); }}
                    className="w-full mt-2 flex items-center justify-center gap-2 p-2 rounded bg-primary text-primary-foreground text-sm hover:bg-primary/90"
                  >
                    <Upload className="w-4 h-4" />
                    Upload Audio
                  </button>
                </div>
              )}
            </div>
            
            <ToolButton
              icon={<Camera className="w-3.5 h-3.5" />}
              label="Snapshot"
              onClick={() => {}}
            />
            
            <div className="relative" ref={volumeBtnRef} data-toolbar-popover>
              <ToolButton
                icon={
                  currentVolume === 0
                    ? <VolumeX className="w-3.5 h-3.5" />
                    : currentVolume <= 50
                      ? <Volume1 className="w-3.5 h-3.5" />
                      : <Volume2 className="w-3.5 h-3.5" />
                }
                label={
                  !hasVolumeClips
                    ? "Volume — select a video or audio clip"
                    : `Volume ${currentVolume}% · Click for slider · Double-click to ${currentVolume === 0 ? "unmute" : "mute"}`
                }
                isActive={openDropdown === "volume"}
                onClick={(e) => {
                  e.stopPropagation();
                  if (!hasVolumeClips) return;
                  setOpenDropdown(openDropdown === "volume" ? null : "volume");
                }}
                onDoubleClick={(e) => {
                  e.stopPropagation();
                  if (!hasVolumeClips) return;
                  handleVolumeChange(currentVolume === 0 ? lastNonZeroVolumeRef.current : 0);
                }}
              />
            </div>
            
            <div className="relative" data-toolbar-popover>
              <ToolButton
                icon={<AudioWaveform className="w-3.5 h-3.5" />}
                label="Waveform"
                isActive={waveformMeterVisible}
                onClick={() => {
                  if (waveformMeterVisible) {
                    toggleWaveformMeter(false);
                    setOpenDropdown(null);
                  } else {
                    toggleWaveformMeter(true);
                    setOpenDropdown("waveform");
                  }
                }}
              />
              {openDropdown === "waveform" && (
                <div className="absolute top-full left-1/2 -translate-x-1/2 mt-1 w-36 bg-card border rounded-md shadow-lg z-50 p-3 flex flex-col items-center gap-2" onClick={(e) => e.stopPropagation()}>
                  <div className="text-[10px] font-medium text-muted-foreground uppercase tracking-wider">Waveform Meter</div>
                  <div className="text-[10px] text-muted-foreground text-center leading-tight">
                    Real-time dB meter shown on the right side of the timeline
                  </div>
                  <div className="flex items-center gap-1.5 text-[10px] text-emerald-500">
                    <span className="w-1.5 h-1.5 rounded-full bg-emerald-500 animate-pulse" />
                    Meter visible
                  </div>
                  <button
                    onClick={() => {
                      toggleWaveformMeter(false);
                      setOpenDropdown(null);
                    }}
                    className="text-[10px] px-2 py-1 rounded bg-muted hover:bg-muted/80 w-full mt-1"
                  >
                    Hide Meter
                  </button>
                </div>
              )}
            </div>

            <ToolButton
              icon={<Diamond className="w-3.5 h-3.5" />}
              label="Keyframes"
              isActive={keyframeEditorVisible}
              onClick={() => toggleKeyframeEditor(!keyframeEditorVisible)}
            />
          </div>
        </div>
      </div>
      {openDropdown === "volume" && volumeAnchor && typeof document !== "undefined" && createPortal(
        // Fixed to the viewport but anchored live to the button rect (scroll/
        // resize tracked above) so the slider stays glued to the Volume button
        // even though the toolbar is an overflow-x scroll container.
        <div
          className="fixed z-[10010] flex flex-col items-center"
          style={{ left: volumeAnchor.x, top: volumeAnchor.y - 4, transform: "translate(-50%, -100%)" }}
          onClick={(e) => e.stopPropagation()}
          onPointerDown={(e) => e.stopPropagation()}
          onDoubleClick={(e) => e.stopPropagation()}
        >
          <VolumeSlider
            value={currentVolume}
            mixed={!allVolumesEqual && volumeTargets.length > 1}
            onDragStart={handleVolumeDragStart}
            onChange={handleVolumeChange}
            onDragEnd={handleVolumeDragEnd}
          />
        </div>,
        document.body
      )}
    </div>
  );
}

export default MediaToolbar;

