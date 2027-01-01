/**
 * timeline-context-menu-manager.tsx
 *
 * Renders the clip context menu, rename modal, speed/duration modal,
 * and auto-cut silence panel, and wires all contextual clip actions.
 */

import React, { useState, useCallback } from "react";
import { engineStore, getLinkedClipIds, type Clip, type Project } from "../engine/engine-core";
import {
  linkClips,
  unlinkClips,
  mergeClips,
  unmergeClip,
  setClipLabel,
  setRotoscopePanelOpen,
  setPlaybackRate,
  updateTransform,
  setSelection,
} from "../engine/commands";
import ClipContextMenu from "./clip-context-menu";
import AutoCutSilencePanel from "./auto-cut-silence-panel";
import ClipThisVideoPanel from "./clip-this-video-panel";
import RippleDeletePreviewPanel from "../panels/ripple-delete-preview-panel";
import type { RipplePlan } from "./ripple-preview";
import { RenameDialog, SpeedDialog } from "./timeline-dialogs";
import { PREVIEW_RENDER_IN_TO_OUT_EVENT } from "../hooks/use-preview-render-status";
import { usePanelVisibility } from "../panel-visibility-context";
import { useClipAdoptionActions } from "./useClipAdoptionActions";

interface ClipContextMenuState {
  x: number;
  y: number;
  clipId: string;
  clipName: string;
  clipType: string;
  isEnabled: boolean;
  isLocked: boolean;
  isLinked: boolean;
}

interface TimelineContextMenuManagerProps {
  clipContextMenu: ClipContextMenuState | null;
  setClipContextMenu: (menu: ClipContextMenuState | null) => void;
  selection: string[];
  handleCut: () => void;
  handleCopy: () => void;
  handlePaste: () => void;
  doRipple: (regions: { from: number; to: number }[]) => void;
  clipById: Map<string, Clip>;
  dispatch: (cmd: any) => void;
  ripplePreview: RipplePlan | null;
  rippleProject: Project | null;
  handleRippleCancel: () => void;
  handleRippleConfirm: () => void;
}

export const TimelineContextMenuManager: React.FC<TimelineContextMenuManagerProps> = ({
  clipContextMenu,
  setClipContextMenu,
  selection,
  handleCut,
  handleCopy,
  handlePaste,
  doRipple,
  clipById,
  dispatch,
  ripplePreview,
  rippleProject,
  handleRippleCancel,
  handleRippleConfirm,
}) => {
  const [autoCutClipId, setAutoCutClipId] = useState<string | null>(null);
  const [clipThisVideo, setClipThisVideo] = useState<{ clipId: string; clipName: string } | null>(null);
  const [renameTarget, setRenameTarget] = useState<{ clipId: string; name: string } | null>(null);
  const [renameValue, setRenameValue] = useState("");
  const [speedTarget, setSpeedTarget] = useState<{
    clipId: string;
    rate: number;
    durationMs: number;
  } | null>(null);
  const [speedValue, setSpeedValue] = useState(1);
  const { setPanelVisible } = usePanelVisibility();
  const { adopted, dialogs: adoptionDialogs } = useClipAdoptionActions(
    clipContextMenu,
    () => setClipContextMenu(null),
    dispatch,
  );

  const handleGroup = useCallback(() => {
    setClipContextMenu(null);
    const ids = (selection && selection.length > 0 ? selection : []) as string[];
    if (ids.length < 2) return;
    dispatch(linkClips(ids));
  }, [selection, dispatch, setClipContextMenu]);

  const handleUngroup = useCallback(() => {
    setClipContextMenu(null);
    const ids = (selection && selection.length > 0 ? selection : []) as string[];
    if (ids.length === 0) return;
    dispatch(unlinkClips(ids));
  }, [selection, dispatch, setClipContextMenu]);

  const handleRenderInToOut = useCallback(() => {
    setClipContextMenu(null);
    const state = engineStore.getState();
    const markIn = state.ui?.markIn ?? null;
    const markOut = state.ui?.markOut ?? null;
    let detail: { fromMs?: number; toMs?: number } = {};
    if (markIn != null && markOut != null) {
      detail = { fromMs: Math.min(markIn, markOut), toMs: Math.max(markIn, markOut) };
    } else if (markIn != null) {
      detail = { fromMs: markIn };
    } else if (markOut != null) {
      detail = { toMs: markOut };
    }
    window.dispatchEvent(
      new CustomEvent(PREVIEW_RENDER_IN_TO_OUT_EVENT, { detail }),
    );
  }, [setClipContextMenu]);

  const openRename = useCallback(() => {
    const cid = clipContextMenu?.clipId;
    const name = clipContextMenu?.clipName ?? "";
    setClipContextMenu(null);
    if (!cid) return;
    // Exactly one overlay may be open: rename/speed/autoCut are mutually
    // exclusive by construction.
    setSpeedTarget(null);
    setAutoCutClipId(null);
    setRenameTarget({ clipId: cid, name });
    setRenameValue(name);
  }, [clipContextMenu, setClipContextMenu]);

  const confirmRename = useCallback(() => {
    if (!renameTarget) return;
    const v = renameValue.trim();
    if (v && v !== renameTarget.name) {
      dispatch({ type: "UPDATE_CLIP", payload: { clipId: renameTarget.clipId, name: v } });
    }
    setRenameTarget(null);
  }, [renameTarget, renameValue, dispatch]);

  const openSpeedDialog = useCallback(() => {
    const cid = clipContextMenu?.clipId;
    setClipContextMenu(null);
    if (!cid) return;
    setRenameTarget(null);
    setAutoCutClipId(null);
    const clip = engineStore.getState().clips[cid] as Clip | undefined;
    if (!clip) return;
    const rate = (clip.details?.playbackRate as number) ?? 1;
    const dur = clip.display.to - clip.display.from;
    setSpeedTarget({ clipId: cid, rate, durationMs: dur });
    setSpeedValue(rate);
  }, [clipContextMenu, setClipContextMenu]);

  const confirmSpeed = useCallback(() => {
    if (!speedTarget) return;
    const clamped = Math.max(0.1, Math.min(4, Number(speedValue) || 1));
    dispatch(setPlaybackRate(speedTarget.clipId, clamped));
    setSpeedTarget(null);
  }, [speedTarget, speedValue, dispatch]);

  const applyScale = useCallback(
    (mode: "cover" | "contain") => {
      const cid = clipContextMenu?.clipId;
      setClipContextMenu(null);
      if (!cid) return;
      const state = engineStore.getState();
      const clip = state.clips[cid] as Clip | undefined;
      if (!clip) return;
      let srcW = (clip.details?.width as number) ?? 0;
      let srcH = (clip.details?.height as number) ?? 0;
      if (!srcW || !srcH) {
        const up = (state.uploads ?? []).find(
          (u: any) =>
            u.id === (clip as any).assetId || u.objectUrl === (clip.details as any)?.src,
        );
        srcW = (up as any)?.width ?? 0;
        srcH = (up as any)?.height ?? 0;
      }
      if (!srcW || !srcH) {
        srcW = 1920;
        srcH = 1080;
      }
      const seq = state.sequences[state.rootSequenceId] as any;
      const canvasW = seq?.canvas?.width ?? 1920;
      const canvasH = seq?.canvas?.height ?? 1080;
      const sCover = Math.max(canvasW / srcW, canvasH / srcH);
      const sContain = Math.min(canvasW / srcW, canvasH / srcH);
      const s = mode === "cover" ? sCover : sContain;
      dispatch(updateTransform(cid, { scaleX: s, scaleY: s, x: 0, y: 0 }));
    },
    [clipContextMenu, dispatch, setClipContextMenu],
  );

  return (
    <>
      {clipContextMenu && (
        <ClipContextMenu
          x={clipContextMenu.x}
          y={clipContextMenu.y}
          clipId={clipContextMenu.clipId}
          clipName={clipContextMenu.clipName}
          clipType={clipContextMenu.clipType}
          isEnabled={clipContextMenu.isEnabled}
          isLocked={clipContextMenu.isLocked}
          isLinked={clipContextMenu.isLinked}
          onClose={() => setClipContextMenu(null)}
          onCut={handleCut}
          onCopy={handleCopy}
          onPaste={handlePaste}
          onClear={() => {
            const id = clipContextMenu?.clipId;
            if (id) {
              dispatch({ type: "DELETE_CLIP", payload: { clipIds: [id] } });
            }
            setClipContextMenu(null);
          }}
          onRippleDelete={() => {
            const state = engineStore.getState();
            const clipId = clipContextMenu.clipId;
            const clip = state.clips[clipId];
            let regions: { from: number; to: number }[] = [];
            const markIn = state.ui.markIn;
            const markOut = state.ui.markOut;
            if (markIn != null && markOut != null && markIn !== markOut) {
              regions = [{ from: Math.min(markIn, markOut), to: Math.max(markIn, markOut) }];
            } else if (selection && selection.length > 1) {
              regions = selection
                .map((id) => state.clips[id])
                .filter(Boolean)
                .map((c) => ({ from: (c as Clip).display.from, to: (c as Clip).display.to }));
            } else if (clip) {
              regions = [{ from: clip.display.from, to: clip.display.to }];
            } else {
              setClipContextMenu(null);
              return;
            }
            const captured = [...regions];
            setClipContextMenu(null);
            requestAnimationFrame(() => doRipple(captured));
          }}
          onToggleEnable={() => {
            const state = engineStore.getState();
            const clip = state.clips[clipContextMenu.clipId];
            if (!clip) return;
            const currentlyEnabled = clip.details?.enabled !== false;
            const newEnabled = !currentlyEnabled;
            const idsToToggle = clip.linkGroupId
              ? getLinkedClipIds(state, clip.id)
              : [clip.id];
            for (const cid of idsToToggle) {
              dispatch({
                type: "UPDATE_CLIP",
                payload: { clipId: cid, details: { enabled: newEnabled } },
              });
            }
            setClipContextMenu(null);
          }}
          onToggleLink={() => {
            const state = engineStore.getState();
            const clip = state.clips[clipContextMenu.clipId];
            if (!clip) return;
            const isCurrentlyLinked = !!clip.linkGroupId;
            const selClips = (selection ?? [])
              .map((id) => state.clips[id])
              .filter(Boolean) as Clip[];
            if (selClips.length < 2) {
              setClipContextMenu(null);
              return;
            }
            if (isCurrentlyLinked) {
              dispatch(unlinkClips(selection!));
            } else {
              dispatch(linkClips(selection!));
            }
            setClipContextMenu(null);
          }}
          onRename={openRename}
          onSpeedDuration={openSpeedDialog}
          onNest={() => {
            setClipContextMenu(null);
          }}
          onLabel={(color: string) => {
            if (selection) {
              for (const clipId of selection) {
                dispatch(setClipLabel(clipId, color || undefined));
              }
            }
            setClipContextMenu(null);
          }}
          onScaleToFrame={() => applyScale("cover")}
          onFitToFrame={() => applyScale("contain")}
          onAutoCutSilence={() => {
            setRenameTarget(null);
            setSpeedTarget(null);
            setRenameValue("");
            setAutoCutClipId(clipContextMenu.clipId);
            setClipContextMenu(null);
          }}
          onCleanAudioLab={() => {
            const clipId = clipContextMenu.clipId;
            setClipContextMenu(null);
            if (!clipId) return;
            dispatch(setSelection([clipId]));
            setPanelVisible("audioLab", true);
            window.dispatchEvent(new CustomEvent("octavius:open-audio-lab"));
          }}
          onClipThisVideo={() => {
            const id = clipContextMenu.clipId;
            const name = clipContextMenu.clipName;
            setRenameTarget(null);
            setSpeedTarget(null);
            setAutoCutClipId(null);
            setClipContextMenu(null);
            if (id) setClipThisVideo({ clipId: id, clipName: name });
          }}
          onSelectTrackClips={() => {
            const clip = clipById.get(clipContextMenu.clipId);
            if (!clip) return;
            const track = engineStore.getState().tracks[clip.trackId];
            if (!track) return;
            dispatch(setSelection(track.clipIds));
            setClipContextMenu(null);
          }}
          onAddTrack={() => {
            setClipContextMenu(null);
            window.dispatchEvent(new CustomEvent("opentrackmodal"));
          }}
          onRotoscope={() => {
            const clipId = clipContextMenu.clipId;
            setClipContextMenu(null);
            if (clipId) {
              dispatch({ type: "SET_SELECTION", payload: { clipIds: [clipId] } });
            }
            dispatch(setRotoscopePanelOpen(true));
            try {
              (window as any).__panelToggleAnimated?.("rotoscopePanel");
            } catch {}
          }}
          onGroup={handleGroup}
          onUngroup={handleUngroup}
          onRenderInToOut={handleRenderInToOut}
          adopted={adopted}
          isGrouped={(() => {
            const ids = (selection ?? []) as string[];
            if (ids.length < 2) return false;
            const st = engineStore.getState();
            const first = st.clips[ids[0]];
            if (!first?.linkGroupId) return false;
            return ids.every((id) => st.clips[id]?.linkGroupId === first.linkGroupId);
          })()}
          onMerge={() => {
            const state = engineStore.getState();
            const sel = state.ui.selection;
            if (sel && sel.length === 2) {
              dispatch(mergeClips(sel));
            }
            setClipContextMenu(null);
          }}
          onUnmerge={() => {
            dispatch(unmergeClip(clipContextMenu.clipId));
            setClipContextMenu(null);
          }}
          isMergeable={(() => {
            const state = engineStore.getState();
            const sel = state.ui.selection;
            if (!sel || sel.length !== 2) return false;
            const clipA = state.clips[sel[0]];
            const clipB = state.clips[sel[1]];
            if (!clipA || !clipB) return false;
            if (clipA.trackId !== clipB.trackId || clipA.type !== clipB.type) return false;
            const [first, second] =
              clipA.display.from <= clipB.display.from ? [clipA, clipB] : [clipB, clipA];
            if (first.display.to !== second.display.from) return false;
            if (
              (clipA.type === "video" || clipA.type === "audio") &&
              (clipA.appliedEffects.length > 0 || clipB.appliedEffects.length > 0)
            )
              return false;
            return true;
          })()}
          isUnmergeable={(() => {
            const state = engineStore.getState();
            const clip = state.clips[clipContextMenu.clipId];
            return !!clip?.isMerged && clip.appliedEffects.length === 0;
          })()}
        />
      )}

      {autoCutClipId && (
        <AutoCutSilencePanel
          clipId={autoCutClipId}
          onClose={() => setAutoCutClipId(null)}
        />
      )}

      {clipThisVideo && (
        <ClipThisVideoPanel
          clipId={clipThisVideo.clipId}
          clipName={clipThisVideo.clipName}
          onClose={() => setClipThisVideo(null)}
        />
      )}

      <RenameDialog
        renameTarget={renameTarget}
        setRenameTarget={setRenameTarget}
        renameValue={renameValue}
        setRenameValue={setRenameValue}
        confirmRename={confirmRename}
      />

      {ripplePreview && rippleProject && (
        <RippleDeletePreviewPanel
          plan={ripplePreview}
          project={rippleProject}
          onClose={handleRippleCancel}
          onConfirm={handleRippleConfirm}
        />
      )}

      <SpeedDialog
        speedTarget={speedTarget}
        setSpeedTarget={setSpeedTarget}
        speedValue={speedValue}
        setSpeedValue={setSpeedValue}
        confirmSpeed={confirmSpeed}
      />
      {adoptionDialogs}
    </>
  );
};
