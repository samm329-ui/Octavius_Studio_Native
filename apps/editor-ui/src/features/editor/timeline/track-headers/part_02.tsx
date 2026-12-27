// Part 2 of the split module (mechanical; logic unchanged).
import type { TrackHeadersProps } from "./part_01";
import { assignLabels } from "./part_01";
import { useCallback, useState, useEffect } from "react";
import { cn } from "@/lib/utils";
import { Lock, Unlock, Eye, EyeOff, VolumeX, Volume2 } from "lucide-react";
import { useEngineDispatch, useEngineSelector } from "../../engine/engine-provider";
import { updateTrack, addTrack, removeTrack } from "../../engine/commands";
import { createTrack, getTrackGroup, engineStore, type EditorCommand, type Project } from "../../engine/engine-core";
import { captureOwnedEditSnapshot, dispatchEditorCommands, isOwnedEditCurrent, stableEditJson, submitOwnedNativeBatch } from "../../bridge/dispatch-facade";
import { isNativeShell } from "../../bridge/native-event-bridge";
import { nativeProjectionTransactions } from "../../bridge/native-projection-transactions";
import ContextMenu from "../context-menu";
import AddTracksModal from "../add-tracks-modal";
import DeleteTrackModal from "../delete-track-modal";
import { NewTrackPreviewHeaderRow } from "../track-preview-lane";
import { useAudioEditor } from "../../panels/audio-workspace/audio-editor-store";


/** Commit a track gesture without sharing a native batch with other controls. */
async function commitTrackCommands(commands: EditorCommand[], tracks: Project["tracks"], label: string) {
  const signature = stableEditJson(tracks);
  if (!commands.length || stableEditJson(engineStore.getState().tracks) !== signature) return;
  const owner = await captureOwnedEditSnapshot();
  if (!owner || !isOwnedEditCurrent(owner) || stableEditJson(owner.project.tracks) !== signature) return;
  if (!isNativeShell()) {
    engineStore.beginBatch();
    let dispatched: Promise<boolean | null>;
    try { dispatched = dispatchEditorCommands(commands); }
    finally { engineStore.endBatch(label); }
    await dispatched;
    return;
  }
  if (!owner.fence) return;
  const result = await submitOwnedNativeBatch(commands, owner.fence);
  if (result.status !== "committed") console.error("[timeline] track edit was not confirmed", result);
  nativeProjectionTransactions.request(owner.generation);
}

export default function TrackHeaders({ tracks, segmentHeights = {}, defaultLaneHeight = 36, onSegmentResize, onSegmentResizeStart, contentMinHeight, previewTrackId, previewCollapsing, previewActive }: TrackHeadersProps) {
  const dispatch = useEngineDispatch();
  const { state: audioUi, store: audioStore } = useAudioEditor();
  const selectedTrackId = audioUi.selectedTrackId;
  const { labels, groupOrder } = assignLabels(tracks);
  const [collapsedGroups, setCollapsedGroups] = useState<Set<string>>(new Set());
  const allTracks = useEngineSelector((state) => state.tracks);

  const toggleSolo = useCallback(
    (trackId: string, solo: boolean | undefined) => {
      dispatch(updateTrack(trackId, { solo: !(solo ?? false) }));
    },
    [dispatch],
  );

  // Context menu state
  const [contextMenu, setContextMenu] = useState<{ x: number; y: number } | null>(null);
  const [showAddTracksModal, setShowAddTracksModal] = useState(false);
  const [showDeleteTrackModal, setShowDeleteTrackModal] = useState(false);

  // Listen for custom event from File menu to open Add Track modal
  useEffect(() => {
    const handler = () => setShowAddTracksModal(true);
    window.addEventListener("opentrackmodal", handler);
    return () => window.removeEventListener("opentrackmodal", handler);
  }, []);
  useEffect(() => {
    const h = () => setShowDeleteTrackModal(true);
    window.addEventListener("opendeletetrackmodal", h);
    return () => window.removeEventListener("opendeletetrackmodal", h);
  }, []);

  const toggleGroupCollapse = useCallback((group: string) => {
    setCollapsedGroups(prev => {
      const next = new Set(prev);
      if (next.has(group)) {
        next.delete(group);
      } else {
        next.add(group);
      }
      return next;
    });
  }, []);

  const getTrackHeight = (group: string) => (segmentHeights ?? {})[group] ?? defaultLaneHeight;

  const toggleLock = useCallback(
    (trackId: string, locked: boolean) => dispatch(updateTrack(trackId, { locked: !locked })),
    [dispatch]
  );
  const toggleMute = useCallback(
    (trackId: string, muted: boolean) => dispatch(updateTrack(trackId, { muted: !muted })),
    [dispatch]
  );
  const toggleHide = useCallback(
    (trackId: string, hidden: boolean) => dispatch(updateTrack(trackId, { hidden: !hidden })),
    [dispatch]
  );

  const handleContextMenu = useCallback((e: React.MouseEvent) => {
    e.preventDefault();
    setContextMenu({ x: e.clientX, y: e.clientY });
  }, []);

  const handleAddTrack = useCallback(() => {
    // Count existing tracks by type
    const videoTracks = Object.values(allTracks).filter(t => t.group === "video");
    const audioTracks = Object.values(allTracks).filter(t => t.group === "audio");
    const textTracks = Object.values(allTracks).filter(t => t.group === "text");
    const subtitleTracks = Object.values(allTracks).filter(t => t.group === "subtitle");

    // Helper to extract track number from name like "V1" -> 1
    const getTrackNumber = (name: string) => {
      const match = name.match(/[0-9]+/);
      return match ? parseInt(match[0]) : 1;
    };

    // Find highest number for each track type
    const maxVideoNum = videoTracks.length > 0 
      ? Math.max(...videoTracks.map(t => getTrackNumber(t.name))) 
      : 0;
    const maxAudioNum = audioTracks.length > 0 
      ? Math.max(...audioTracks.map(t => getTrackNumber(t.name))) 
      : 0;

    // Add video track with next number
    const newVideoNumber = maxVideoNum + 1;
    const newTrack = createTrack("video", { 
      name: `V${newVideoNumber}`,
      order: videoTracks.length
    });
    dispatch(addTrack(newTrack));
  }, [dispatch, allTracks]);

  const handleDeleteTracks = useCallback((config: {
    video: { enabled: boolean; tracksToDelete: string[] };
    audio: { enabled: boolean; tracksToDelete: string[] };
    text: { enabled: boolean; tracksToDelete: string[] };
    subtitle: { enabled: boolean; tracksToDelete: string[] };
  }) => {
    const commands: EditorCommand[] = [];
    const dispatch = (command: EditorCommand) => { commands.push(command); };
    // Delete tracks for each type with smart renaming
    const deleteTracksOfType = (group: string, trackIds: string[]) => {
      if (trackIds.length === 0) return;
      
      const tracksOfType = Object.values(allTracks)
        .filter(t => getTrackGroup(t) === group)
        .map(t => ({ ...t }))
        .sort((a, b) => a.order - b.order);
      
      const prefix = group === "video" ? "V" : group === "audio" ? "A" : group === "text" ? "T" : "S";
      
      // Get indices of tracks to delete
      const deleteIndices = trackIds.map(id => {
        const track = tracksOfType.find(t => t.id === id);
        return track ? tracksOfType.indexOf(track) : -1;
      }).filter(i => i >= 0).sort((a, b) => b - a); // Sort descending
      
      // Delete each track (highest index first)
      for (const idx of deleteIndices) {
        const track = tracksOfType[idx];
        
        // First delete the clips on this track (they'll be lost)
        // Then rename tracks that come after (shift numbers down)
        for (let j = idx + 1; j < tracksOfType.length; j++) {
          const nextTrack = tracksOfType[j];
          const currentNum = parseInt(nextTrack.name.replace(prefix, ""));
          if (!isNaN(currentNum)) {
            nextTrack.name = `${prefix}${currentNum - 1}`;
            dispatch(updateTrack(nextTrack.id, { name: nextTrack.name }));
            dispatch(updateTrack(nextTrack.id, { order: j - 1 }));
          }
        }
        
        // Finally delete the track
        dispatch(removeTrack(track.id));
        
        // Update local list
        tracksOfType.splice(idx, 1);
      }
    };
    
    if (config.video.enabled && config.video.tracksToDelete.length > 0) {
      deleteTracksOfType("video", config.video.tracksToDelete);
    }
    if (config.audio.enabled && config.audio.tracksToDelete.length > 0) {
      deleteTracksOfType("audio", config.audio.tracksToDelete);
    }
    if (config.text.enabled && config.text.tracksToDelete.length > 0) {
      deleteTracksOfType("text", config.text.tracksToDelete);
    }
    if (config.subtitle.enabled && config.subtitle.tracksToDelete.length > 0) {
      deleteTracksOfType("subtitle", config.subtitle.tracksToDelete);
    }
    void commitTrackCommands(commands, allTracks, "Delete tracks").catch(console.error);
  }, [dispatch, allTracks]);

  const toggleAllOutput = useCallback((kind: "video" | "audio") => {
    const targets = Object.values(allTracks).filter((t) =>
      kind === "video" ? t.type === "video" || t.type === "overlay" : t.type === "audio",
    );
    if (targets.length === 0) return;
    const commands = targets.map(track => updateTrack(track.id, { hidden: !track.hidden }));
    void commitTrackCommands(commands, allTracks, "Toggle all output").catch(console.error);
  }, [dispatch, allTracks]);

  const handleToggleAllVideoOutput = useCallback(
    () => toggleAllOutput("video"),
    [toggleAllOutput],
  );

  const handleToggleAllAudioOutput = useCallback(
    () => toggleAllOutput("audio"),
    [toggleAllOutput],
  );

  return (
    <>
      <div className="w-full h-auto relative group" onContextMenu={handleContextMenu} style={contentMinHeight ? { minHeight: contentMinHeight } : undefined}>
        {groupOrder.map(({ group, tracks: groupTracks }, groupIndex) => {
          const groupHeight = groupTracks.length * getTrackHeight(group);
          const isCollapsed = collapsedGroups?.has(group);
          return (
          <div key={group} className="relative">
            {/* Group separator - matches timeline.tsx */}
            {groupIndex > 0 && (
              <div className="border-b border-[rgba(255,255,255,0.04)]" style={{ height: 4 }} />
            )}
            {/* Resize handle spans exactly this group's height */}
            {!isCollapsed && (
              <div
                className="absolute right-0 cursor-row-resize opacity-0 group-hover:opacity-100 transition-opacity z-10"
                style={{ 
                  height: groupHeight,
                  top: 0,
                  bottom: 0
                }}
                onMouseDown={(e) => {
                  if (!onSegmentResize) return;
                  e.preventDefault();
                  e.stopPropagation();
                  const startY = e.clientY;
                  onSegmentResizeStart?.(group);
                  // rAF-coalesced: the resize callback drives a full timeline
                  // re-layout, so it must run once per FRAME, not per event.
                  // Delta is cumulative from drag start (see
                  // onSegmentResizeStart) â€” the old per-event cumulative
                  // delta applied against already-updated state made heights
                  // compound to the clamp almost instantly.
                  let raf: number | null = null;
                  let pendingDelta = 0;
                  const flush = () => {
                    raf = null;
                    onSegmentResize(group, pendingDelta);
                    pendingDelta = 0;
                  };
                  const handleMouseMove = (moveEvt: MouseEvent) => {
                    pendingDelta = startY - moveEvt.clientY;
                    if (raf === null) raf = requestAnimationFrame(flush);
                  };
                  const handleMouseUp = () => {
                    document.removeEventListener('mousemove', handleMouseMove);
                    document.removeEventListener('mouseup', handleMouseUp);
                    if (raf !== null) {
                      cancelAnimationFrame(raf);
                      raf = null;
                    }
                  };
                  document.addEventListener('mousemove', handleMouseMove);
                  document.addEventListener('mouseup', handleMouseUp);
                }}
              >
                <div className="absolute right-0 top-2 bottom-2 w-1 bg-primary/50 hover:bg-primary rounded-full" />
                <div className="absolute top-0 right-0 translate-x-[3px] w-2.5 h-2.5 rounded-full bg-primary/70 hover:bg-primary border border-border/50" />
                <div className="absolute bottom-0 right-0 translate-x-[3px] w-2.5 h-2.5 rounded-full bg-primary/70 hover:bg-primary border border-border/50" />
              </div>
            )}
            {!isCollapsed && groupTracks.map((track) => {
              const info = labels.get(track.id);
              if (!info) return null;
              const { label, group: trackGroup } = info;
              const isAudio = trackGroup === "audio";
              const isPreview = previewTrackId != null && track.id === previewTrackId;
              if (isPreview) {
                return (
                  <NewTrackPreviewHeaderRow
                    key={track.id}
                    label={label}
                    trackHeight={getTrackHeight(group)}
                    collapsing={!!previewCollapsing}
                    active={!!previewActive}
                    isAudio={isAudio}
                  />
                );
              }

              return (
                <div
                  key={track.id}
                  className={cn(
                    "flex items-center justify-start gap-2 px-2 border-b border-[rgba(255,255,255,0.04)] bg-transparent cursor-pointer hover:bg-[rgba(255,255,255,0.02)]",
                    track.locked && "opacity-50",
                    selectedTrackId === track.id && "ring-1 ring-inset ring-[#8B78D6]/60 bg-[#191922]"
                  )}
                  style={{ height: getTrackHeight(group) }}
                  onClick={() => audioStore.setSelectedTrackId(track.id)}
                >
                  <span className="text-[11px] font-semibold text-[#D4D4DC]">{label}</span>

                  <div className="flex items-center gap-1">
                    <button
                      onClick={() => toggleHide(track.id, track.hidden)}
                      className={cn(
                        "p-1 rounded transition-colors",
                        track.hidden
                          ? "text-red-400 hover:bg-white/10"
                          : "text-muted-foreground/50 hover:text-muted-foreground hover:bg-white/5"
                      )}
                      title={isAudio ? (track.hidden ? "Enable track audio" : "Disable track audio") : (track.hidden ? "Show track" : "Hide track")}
                    >
                      {isAudio ? (track.hidden ? <VolumeX className="w-3 h-3" /> : <Volume2 className="w-3 h-3" />) : (track.hidden ? <EyeOff className="w-3 h-3" /> : <Eye className="w-3 h-3" />)}
                    </button>
                    <button
                      onClick={() => toggleLock(track.id, track.locked)}
                      className={cn(
                        "p-1 rounded transition-colors",
                        track.locked
                          ? "text-gray-400 hover:bg-white/10"
                          : "text-muted-foreground/50 hover:text-muted-foreground hover:bg-white/5"
                      )}
                      title={track.locked ? "Unlock track" : "Lock track"}
                    >
                      {track.locked ? <Lock className="w-3 h-3" /> : <Unlock className="w-3 h-3" />}
                    </button>
                    {isAudio && (
                      <button
                        onClick={() => toggleSolo(track.id, track.solo)}
                        className={cn(
                          "p-1 rounded transition-colors text-[9px] font-bold w-5",
                          track.solo
                            ? "text-[#8B78D6] hover:bg-white/10"
                            : "text-muted-foreground/50 hover:text-[#8B78D6] hover:bg-white/5"
                        )}
                        title={track.solo ? "Unsolo track" : "Solo track"}
                      >
                        S
                      </button>
                    )}
                    {isAudio && (
                      <button
                        onClick={() => toggleMute(track.id, track.muted)}
                        className={cn(
                          "p-1 rounded transition-colors text-[9px] font-medium",
                          track.muted
                            ? "text-red-400 hover:bg-white/10"
                            : "text-muted-foreground/50 hover:text-muted-foreground hover:bg-white/5"
                        )}
                        title={track.muted ? "Unmute track" : "Mute track"}
                      >
                        M
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
          );
        })}
      </div>

      {/* Context Menu */}
      {contextMenu && (
        <ContextMenu
          x={contextMenu.x}
          y={contextMenu.y}
          onClose={() => setContextMenu(null)}
          onAddTrack={() => setShowAddTracksModal(true)}
          onDeleteTrack={() => setShowDeleteTrackModal(true)}
          onToggleAllVideoOutput={handleToggleAllVideoOutput}
          onToggleAllAudioOutput={handleToggleAllAudioOutput}
        />
      )}

      {/* Add Tracks Modal */}
      {showAddTracksModal && (
        <AddTracksModal
          onClose={() => setShowAddTracksModal(false)}
          onAddTracks={(config) => {
            const commands: EditorCommand[] = [];
            const dispatch = (command: EditorCommand) => { commands.push(command); };
            // Premiere-style: after insertion, EVERY track in the group is
            // renumbered contiguously (1..n) with unique names; both
            // `name` and `order` are dispatched — no ties, no duplicates.
            // New lanes carry the chosen audio format through createTrack.
            const addTracksOfType = (
              type: "video" | "audio" | "submix",
              amount: number,
              placement: string,
              format?: "stereo" | "mono" | "adaptive" | "5.1",
            ) => {
              const groupKind = type === "submix" ? "audio" : type;
              const prefix = groupKind === "video" ? "V" : "A";
              const createType: "video" | "audio" =
                groupKind === "video" ? "video" : "audio";
              const tracksOfType = Object.values(allTracks).filter(t =>
                t.group === groupKind
              );

              // Sort by order to get the current visual sequence.
              tracksOfType.sort((a, b) => a.order - b.order);

              // Parse placement - "After Vx" -> find that lane.
              let insertIndex = tracksOfType.length;
              if (placement !== "At End") {
                const afterTrackName = placement.replace("After ", "");
                const afterIdx = tracksOfType.findIndex(t => t.name === afterTrackName);
                if (afterIdx >= 0) {
                  insertIndex = afterIdx + 1;
                }
              }

              const newTracks = Array.from({ length: amount }, (_, i) =>
                createTrack(createType, {
                  name: `${prefix}${insertIndex + i + 1}`,
                  order: insertIndex + i,
                  ...(format !== undefined ? { format } : {}),
                })
              );

              const merged = [
                ...tracksOfType.slice(0, insertIndex),
                ...newTracks,
                ...tracksOfType.slice(insertIndex),
              ];

              // Renumber the whole merged group to unique contiguous names
              // and orders; the new tracks keep their creation identity and
              // are dispatched afterwards.
              for (let idx = 0; idx < merged.length; idx++) {
                const name = `${prefix}${idx + 1}`;
                const existing = merged[idx];
                if (newTracks.includes(existing as any)) continue;
                if (existing.name !== name || existing.order !== idx) {
                  dispatch(updateTrack(existing.id, { name, order: idx }));
                }
              }
              for (const track of newTracks) {
                dispatch(addTrack(track));
              }
            };

            if (config.video.enabled && config.video.amount > 0) {
              addTracksOfType("video", config.video.amount, config.video.placement);
            }
            if (config.audio.enabled && config.audio.amount > 0) {
              const label = config.audio.trackType as "Stereo" | "5.1" | "Adaptive" | "Mono" | undefined;
              const format = label === "Stereo" ? "stereo" : label === "5.1" ? "5.1" : label === "Adaptive" ? "adaptive" : label === "Mono" ? "mono" : undefined;
              addTracksOfType("audio", config.audio.amount, config.audio.placement, format);
            }
            if (config.submix.enabled && config.submix.amount > 0) {
              const label = config.submix.trackType as "Stereo" | "5.1" | "Adaptive" | "Mono" | undefined;
              const format = label === "Stereo" ? "stereo" : label === "5.1" ? "5.1" : label === "Adaptive" ? "adaptive" : label === "Mono" ? "mono" : undefined;
              addTracksOfType("submix", config.submix.amount, config.submix.placement, format);
            }
            // Handle text tracks
            const addMergedTracksOfGroup = (
              group: "text" | "subtitle",
              prefix: string,
              type: "text" | "caption",
              amount: number,
              placement: string,
            ) => {
              const groupTracks = Object.values(allTracks).filter(t => t.group === group);
              groupTracks.sort((a, b) => a.order - b.order);
              let insertIndex = groupTracks.length;
              if (placement !== "At End") {
                const afterTrackName = placement.replace("After ", "");
                const afterIdx = groupTracks.findIndex(t => t.name === afterTrackName);
                if (afterIdx >= 0) insertIndex = afterIdx + 1;
              }
              const created = Array.from({ length: amount }, (_, i) =>
                createTrack(type, {
                  name: `${prefix}${insertIndex + i + 1}`,
                  order: insertIndex + i,
                })
              );
              const merged = [
                ...groupTracks.slice(0, insertIndex),
                ...created,
                ...groupTracks.slice(insertIndex),
              ];
              for (let idx = 0; idx < merged.length; idx++) {
                const name = `${prefix}${idx + 1}`;
                const existing = merged[idx];
                if (created.includes(existing as any)) continue;
                if (existing.name !== name || existing.order !== idx) {
                  dispatch(updateTrack(existing.id, { name, order: idx }));
                }
              }
              for (const track of created) {
                dispatch(addTrack(track));
              }
            };
            if (config.text?.enabled && config.text.amount > 0) {
              addMergedTracksOfGroup("text", "T", "text", config.text.amount, config.text.placement);
            }
            if (config.subtitle?.enabled && config.subtitle.amount > 0) {
              addMergedTracksOfGroup("subtitle", "S", "caption", config.subtitle.amount, config.subtitle.placement);
            }
            void commitTrackCommands(commands, allTracks, "Add tracks").catch(console.error);
          }}
          tracks={tracks}
        />
      )}

      {/* Delete Track Modal */}
      {showDeleteTrackModal && (
        <DeleteTrackModal
          onClose={() => setShowDeleteTrackModal(false)}
          onDeleteTracks={handleDeleteTracks}
          tracks={tracks}
        />
      )}
    </>
  );
}