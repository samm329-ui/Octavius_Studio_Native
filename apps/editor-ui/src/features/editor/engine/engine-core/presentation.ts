import type { Project } from "./types";
import type { EditorCommand } from "./commands";
import { clampPlayheadToContent } from "./factories";
import type { PreviewGuideState } from "../../scene/guides/types";

// Only transient interface state is handled here. Project content comes from Rust.
const presentationTypes = new Set<string>(['SET_SELECTION', 'SET_PLAYHEAD', 'SET_PLAYING', 'SET_MARK_IN', 'SET_MARK_OUT', 'CLEAR_MARKS', 'SET_PLAYBACK_RATE', 'SET_ZOOM', 'SET_SCROLL', 'SET_TOOL', 'SET_LAYOUT', 'SET_GUIDES', 'SET_ROTOSCOPE_PANEL_OPEN', 'SET_AUDIO_GRAPH_PANEL_OPEN', 'SET_AUDIO_GRAPH_PANEL_POSITION', 'SET_ROTOSCOPE_PANEL_POSITION', 'SET_TEXT_BEHIND_ROTOSCOPE', 'SET_CROP_TARGET', 'SET_CROP_AREA', 'SET_CROP_SRC', 'SET_CROP_ELEMENT', 'SET_CROP_STATE', 'CLEAR_CROP', 'SET_EXPORT_STATE', 'SET_FOLDER_STATE', 'SET_SCENE_MOVEABLE_REF', 'SET_UPLOAD_MODAL', 'SET_VIEW_TIMELINE']);
export function isPresentationCommand(command: EditorCommand): boolean {
  return presentationTypes.has(command.type);
}
export function applyPresentation(state: Project, command: EditorCommand): Project {
  switch (command.type) {
    case "SET_SELECTION":
      return { ...state, ui: { ...state.ui, selection: command.payload.clipIds } };

    case "SET_PLAYHEAD": {
      const clamped = clampPlayheadToContent(state, command.payload.timeMs);
      // Intentionally NOT writing to _tick here. The playhead is a high
      // frequency value and forcing a fresh object reference here would
      // re-render every ui-subscriber 60x/sec. Components that need to
      // track the playhead should read it through PlayheadProvider (a
      // ref-based context) or use _tick readers explicitly.
      return { ...state, ui: { ...state.ui, playheadTime: clamped } };
    }

    case "SET_PLAYING": {
      // Pause resets to false when the playhead is set manually. This
      // mirrors Premiere Pro: any user scrub stops playback.
      return { ...state, ui: { ...state.ui, isPlaying: command.payload.playing } };
    }

    case "SET_MARK_IN": {
      const t = command.payload.timeMs;
      const v = t == null ? null : Math.max(0, t);
      const nextOut =
        v != null && state.ui.markOut != null && v > state.ui.markOut
          ? null
          : state.ui.markOut;
      return { ...state, ui: { ...state.ui, markIn: v, markOut: nextOut } };
    }

    case "SET_MARK_OUT": {
      const t = command.payload.timeMs;
      const v = t == null ? null : Math.max(0, t);
      const nextIn =
        v != null && state.ui.markIn != null && v < state.ui.markIn
          ? null
          : state.ui.markIn;
      return { ...state, ui: { ...state.ui, markIn: nextIn, markOut: v } };
    }

    case "CLEAR_MARKS": {
      return { ...state, ui: { ...state.ui, markIn: null, markOut: null } };
    }

    case "SET_PLAYBACK_RATE": {
      const rate = Math.max(0.1, Math.min(4, command.payload.rate));
      return { ...state, ui: { ...state.ui, playbackRate: rate } };
    }

    case "SET_ZOOM":
      return { ...state, ui: { ...state.ui, zoom: Math.max(0.00005, command.payload.zoom) } };

    case "SET_SCROLL":
      return {
        ...state,
        ui: {
          ...state.ui,
          scrollX: command.payload.scrollX ?? state.ui.scrollX,
          scrollY: command.payload.scrollY ?? state.ui.scrollY,
        },
      };

    case "SET_TOOL":
      return { ...state, ui: { ...state.ui, activeTool: command.payload.tool } };

    case "SET_LAYOUT": {
      const { payload } = command;
      return {
        ...state,
        ui: {
          ...state.ui,
          activeMenuItem: payload.activeMenuItem ?? state.ui.activeMenuItem,
          showMenuItem: payload.showMenuItem ?? state.ui.showMenuItem,
          showControlItem: payload.showControlItem ?? state.ui.showControlItem,
          showToolboxItem: payload.showToolboxItem ?? state.ui.showToolboxItem,
          activeToolboxItem: payload.activeToolboxItem ?? state.ui.activeToolboxItem,
          floatingControl: payload.floatingControl ?? state.ui.floatingControl,
          drawerOpen: payload.drawerOpen ?? state.ui.drawerOpen,
          controItemDrawerOpen: payload.controItemDrawerOpen ?? state.ui.controItemDrawerOpen,
          typeControlItem: payload.typeControlItem ?? state.ui.typeControlItem,
          labelControlItem: payload.labelControlItem ?? state.ui.labelControlItem,
          showVideoScopes: payload.showVideoScopes ?? state.ui.showVideoScopes,
          workspace: payload.workspace ?? state.ui.workspace,
        },
      };
    }

    // ── Preview Guide Overlays ───────────────────────────────────────────
    case "SET_GUIDES": {
      const p = command.payload as Partial<PreviewGuideState> & {
        composition?: Partial<PreviewGuideState["composition"]>;
        aspectRatio?: Partial<PreviewGuideState["aspectRatio"]>;
        safeZone?: Partial<PreviewGuideState["safeZone"]> & { visibleKinds?: Partial<PreviewGuideState["safeZone"]["visibleKinds"]> };
        customOverlay?: Partial<PreviewGuideState["customOverlay"]>;
      };
      return {
        ...state,
        ui: {
          ...state.ui,
          guides: {
            visible: p.visible ?? state.ui.guides.visible,
            snapToGuides: p.snapToGuides ?? state.ui.guides.snapToGuides ?? false,
            composition: { ...state.ui.guides.composition, ...(p.composition ?? {}) },
            aspectRatio: { ...state.ui.guides.aspectRatio, ...(p.aspectRatio ?? {}) },
            safeZone: {
              ...state.ui.guides.safeZone,
              ...(p.safeZone ? { ...p.safeZone, visibleKinds: { ...state.ui.guides.safeZone.visibleKinds, ...(p.safeZone.visibleKinds ?? {}) } } : {}),
            },
            customOverlay: { ...state.ui.guides.customOverlay, ...(p.customOverlay ?? {}) },
          },
        },
      };
    }

    // --- Rotoscope reducer cases ---
    case "SET_ROTOSCOPE_PANEL_OPEN": {
      return { ...state, ui: { ...state.ui, rotoscopePanelOpen: command.payload.open } };
    }
    case "SET_AUDIO_GRAPH_PANEL_OPEN": {
      return { ...state, ui: { ...state.ui, audioGraphPanelOpen: command.payload.open } };
    }
    case "SET_AUDIO_GRAPH_PANEL_POSITION": {
      return { ...state, ui: { ...state.ui, audioGraphPanelPosition: { x: command.payload.x, y: command.payload.y } } };
    }
    case "SET_ROTOSCOPE_PANEL_POSITION": {
      return { ...state, ui: { ...state.ui, rotoscopePanelPosition: { x: command.payload.x, y: command.payload.y } } };
    }
    case "SET_TEXT_BEHIND_ROTOSCOPE": {
      return { ...state, ui: { ...state.ui, sendTextBehindRotoscopeSubject: command.payload.enabled } };
    }
    case "SET_CROP_TARGET":
      return { ...state, ui: { ...state.ui, cropTarget: command.payload.target } };

    case "SET_CROP_AREA":
      return { ...state, ui: { ...state.ui, cropArea: command.payload.area } };

    case "SET_CROP_SRC":
      return { ...state, ui: { ...state.ui, cropSrc: command.payload.src } };

    case "SET_CROP_ELEMENT":
      return { ...state, ui: { ...state.ui, cropElement: command.payload.element } };

    case "SET_CROP_STATE": {
      const { payload } = command;
      return {
        ...state,
        ui: {
          ...state.ui,
          cropFileLoading: payload.fileLoading ?? state.ui.cropFileLoading,
          cropStep: payload.step ?? state.ui.cropStep,
          cropScale: payload.scale ?? state.ui.cropScale,
          cropSize: payload.size ?? state.ui.cropSize,
        },
      };
    }

    case "CLEAR_CROP":
      return {
        ...state,
        ui: {
          ...state.ui,
          cropTarget: null,
          cropArea: [0, 0, 0, 0],
          cropSrc: "",
          cropElement: null,
          cropFileLoading: false,
          cropStep: 0,
          cropScale: 1,
          cropSize: { width: 0, height: 0 },
        },
      };

    // ── Download State ───────────────────────────────────────────────────────
    case "SET_EXPORT_STATE": {
      const { payload } = command;
      const mergedUi = {
          ...state.ui,
          projectId: payload.projectId ?? state.ui.projectId,
          exporting: payload.exporting ?? state.ui.exporting,
          exportType: payload.exportType ?? state.ui.exportType,
          exportProgress: payload.exportProgress ?? state.ui.exportProgress,
          exportOutput: payload.exportOutput !== undefined ? payload.exportOutput : state.ui.exportOutput,
          displayProgressModal: payload.displayProgressModal ?? state.ui.displayProgressModal,
          exportStage: payload.exportStage ?? state.ui.exportStage,
          exportDetail: payload.exportDetail ?? state.ui.exportDetail,
          exportElapsedMs: payload.exportElapsedMs ?? state.ui.exportElapsedMs,
          exportEstimatedMs: payload.exportEstimatedMs ?? state.ui.exportEstimatedMs,
          exportTotalFrames: payload.exportTotalFrames ?? state.ui.exportTotalFrames,
          exportCurrentFrame: payload.exportCurrentFrame ?? state.ui.exportCurrentFrame,
      };
      // Fail-explicit cross-field invariants instead of blind merging — a
      // terminal stage can never coexist with `exporting: true`; otherwise the
      // UI lies about an export that no longer exists.
      const terminalStage =
        mergedUi.exportStage === "done" ||
        mergedUi.exportStage === "cancelled" ||
        mergedUi.exportStage === "error";
      if (terminalStage && mergedUi.exporting) {
        if (typeof console !== "undefined") {
          console.warn(
            `[SET_EXPORT_STATE] forcing exporting=false; terminal stage "${mergedUi.exportStage}" with exporting=true is incoherent`,
          );
        }
        mergedUi.exporting = false;
      }
      return {
        ...state,
        ui: mergedUi,
      };
    }

    // ── Folder State ───────────────────────────────────────────────────────────
    case "SET_FOLDER_STATE": {
      const { payload } = command;
      return {
        ...state,
        ui: {
          ...state.ui,
          valueFolder: payload.valueFolder ?? state.ui.valueFolder,
          folderVideos: payload.folderVideos ?? state.ui.folderVideos,
        },
      };
    }

    case "SET_SCENE_MOVEABLE_REF":
      return { ...state, sceneMoveableRef: command.payload.ref };
    case "SET_UPLOAD_MODAL":
      return { ...state, showUploadModal: command.payload.show };
    case "SET_VIEW_TIMELINE":
      return { ...state, viewTimeline: command.payload.visible };
    default: return state;
  }
}
