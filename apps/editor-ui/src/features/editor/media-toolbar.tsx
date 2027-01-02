"use client";

import { useState, useCallback, useRef, useEffect } from "react";
import { createPortal } from "react-dom";
import { useMenuPortalContainer } from "./layout/menu-portal";
import { MEDIA_ACCEPT } from "@/features/editor/media/detect/accept";
import { useUploadStore, addFileToTimeline, addVideoWithAudioExtraction, type UploadedFile, handleFileUpload } from "@/store/upload-store";
import {
  Video as VideoIcon,
  Image as ImageIcon,
  Music,
  Upload,
  Type,
  CaptionsIcon,
  ChevronDown,
  X,
} from "@/components/shared/premium-lucide";
import { cn } from "@/lib/utils";
import { engineStore, createTrack, type Clip, type EditorCommand } from "./engine/engine-core";
import { dispatchEditorCommand, dispatchEditorCommands } from "./bridge/dispatch-facade";
import { DEFAULT_CAPTION_SCALE } from "./constants/constants";
import { addTrack, addClip, selectClip } from "./engine/commands";
import { selectOrderedTracks } from "./engine/selectors";
import { nanoid } from "nanoid";

/**
 * Toolbar menus are portaled out of the horizontal scroll container. A plain
 * `absolute` child is clipped to the toolbar height by `overflow-x-auto`, so
 * the media lists were effectively unusable, so all three media menus here
 * (Videos, Images, Audio) use this portal pattern.
 */
function ToolbarDropdownPortal({
  anchor,
  className,
  children,
}: {
  anchor: { x: number; y: number } | null;
  className?: string;
  children: React.ReactNode;
}) {
  const container = useMenuPortalContainer() ?? (typeof document !== "undefined" ? document.body : null);
  if (!anchor || !container) return null;
  return createPortal(
    <div
      className={cn("fixed z-[10010]", className)}
      style={{ left: anchor.x, top: anchor.y, transform: "translateX(-50%)" }}
      onClick={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
    >
      {children}
    </div>,
    container
  );
}

interface ToolButtonProps {
  icon: React.ReactNode;
  label: string;
  onClick: (e: React.MouseEvent<HTMLButtonElement>) => void;
  isActive?: boolean;
  emphasized?: boolean;
}

function ToolButton({ icon, label, onClick, isActive, emphasized }: ToolButtonProps) {
  return (
    <button
      onClick={onClick}
      className={cn(
        "flex items-center justify-center flex-none h-7 w-7 cursor-pointer rounded-md border border-transparent bg-transparent text-[#A1A6B0] transition-[color,background-color,border-color] duration-150 shrink-0 hover:bg-[rgba(255,255,255,0.05)] hover:text-foreground",
        isActive
          ? "!bg-[#252930] !text-foreground !border-[rgba(139,120,214,0.4)]"
          : emphasized
            ? "!bg-white/[0.07] !text-foreground !border-white/10"
            : ""
      )}
      title={label}
      aria-label={label}
    >
      {icon}
    </button>
  );
}



function MediaToolbar({ embedded = false }: { embedded?: boolean } = {}) {
  const [openDropdown, setOpenDropdown] = useState<string | null>(null);
  const [menuAnchor, setMenuAnchor] = useState<{ x: number; y: number } | null>(null);
  const menuButtonRef = useRef<HTMLElement | null>(null);
  const openMenu = useCallback((name: string, button: HTMLElement) => {
    menuButtonRef.current = button;
    const rect = button.getBoundingClientRect();
    setMenuAnchor({ x: rect.left + rect.width / 2, y: rect.bottom + 4 });
    setOpenDropdown((current) => (current === name ? null : name));
  }, []);
  useEffect(() => {
    if (!openDropdown) return;
    const updateAnchor = () => {
      const button = menuButtonRef.current;
      if (!button) return;
      const rect = button.getBoundingClientRect();
      setMenuAnchor({ x: rect.left + rect.width / 2, y: rect.bottom + 4 });
    };
    window.addEventListener("scroll", updateAnchor, true);
    window.addEventListener("resize", updateAnchor);
    return () => {
      window.removeEventListener("scroll", updateAnchor, true);
      window.removeEventListener("resize", updateAnchor);
    };
  }, [openDropdown]);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const { uploads } = useUploadStore();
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
        className={`relative flex items-center gap-2 py-1.5 px-2 w-full ${embedded ? "bg-transparent" : "bg-[#101114] border-b border-[rgba(255,255,255,0.05)]"}`}
        onClick={() => openDropdown && setOpenDropdown(null)}
      >
        <div className="overflow-x-auto scrollbar-hidden! flex-1 min-w-0 flex items-center">
          <div className="flex items-center justify-start gap-1.5 w-fit px-0">
            <ToolButton
              icon={<Upload className="w-3.5 h-3.5" />}
              label="Upload Media"
              emphasized
              onClick={() => fileInputRef.current?.click()}
            />
            <span aria-hidden="true" className="mx-1.5 h-5 w-px shrink-0 bg-white/20" />
            <div className="flex items-center gap-1.5" role="group" aria-label="Add content">
              <ToolButton
              icon={<Type className="w-3.5 h-3.5" />}
              label="Text"
              onClick={handleAddText}
            />
              <ToolButton
              icon={<CaptionsIcon className="w-3.5 h-3.5" />}
              label="Captions"
              onClick={handleAddCaption}
            />
            </div>
            <span aria-hidden="true" className="mx-1.5 h-5 w-px shrink-0 bg-white/20" />
            <div className="flex items-center gap-1.5" role="group" aria-label="Media libraries">
            <div className="relative">
              <ToolButton
                icon={<span className="flex items-center gap-0.5"><VideoIcon className="w-3.5 h-3.5" /><ChevronDown className="w-2.5 h-2.5 opacity-60" /></span>}
                label="Videos"
                onClick={(e) => openMenu("videos", e.currentTarget)}
                isActive={openDropdown === "videos"}
              />
              {openDropdown === "videos" && (
                <ToolbarDropdownPortal anchor={menuAnchor} className="w-56 bg-card border rounded-md shadow-lg p-2">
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
                </ToolbarDropdownPortal>
              )}
            </div>
            <div className="relative">
              <ToolButton
                icon={<span className="flex items-center gap-0.5"><ImageIcon className="w-3.5 h-3.5" /><ChevronDown className="w-2.5 h-2.5 opacity-60" /></span>}
                label="Images"
                onClick={(e) => openMenu("images", e.currentTarget)}
                isActive={openDropdown === "images"}
              />
              {openDropdown === "images" && (
                <ToolbarDropdownPortal anchor={menuAnchor} className="w-56 bg-card border rounded-md shadow-lg p-2">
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
                </ToolbarDropdownPortal>
              )}
            </div>
            
            <div className="relative">
              <ToolButton
                icon={<span className="flex items-center gap-0.5"><Music className="w-3.5 h-3.5" /><ChevronDown className="w-2.5 h-2.5 opacity-60" /></span>}
                label="Audio"
                onClick={(e) => openMenu("audios", e.currentTarget)}
                isActive={openDropdown === "audios"}
              />
              {openDropdown === "audios" && (
                <ToolbarDropdownPortal anchor={menuAnchor} className="w-56 bg-card border rounded-md shadow-lg p-2">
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
                </ToolbarDropdownPortal>
              )}
            </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

export default MediaToolbar;

