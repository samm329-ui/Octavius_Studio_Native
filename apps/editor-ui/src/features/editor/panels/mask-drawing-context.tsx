import React, { createContext, useContext, useState, useCallback, useEffect } from "react";
import { useEngineDispatch, useEngineSelector } from "../engine/engine-provider";
import { setTool } from "../engine/commands";

export interface MaskDrawingTarget {
  clipId: string;
  /** Applied-effect id. Null/undefined target means clip-level (opacity) masks. */
  effectId?: string;
}

/** Callback invoked when the user confirms an Object Selection. */
export type ObjectSelectionConfirmCallback = (maskId: string) => void;

interface MaskDrawingContextValue {
  isDrawingMode: boolean;
  /** Where mask drawing commits. null => clip details.masks (opacity system). */
  drawingTarget: MaskDrawingTarget | null;
  enterDrawingMode: (target?: MaskDrawingTarget) => void;
  exitDrawingMode: () => void;
  /** Effect whose mask handles are shown over the preview (set by expanding its editor). */
  activeMaskTarget: MaskDrawingTarget | null;
  setActiveMaskTarget: (target: MaskDrawingTarget | null) => void;
  isMaskDragging: boolean;
  setMaskDragging: (v: boolean) => void;

  /** Object Selection overlay (AI prompt segmentation mode). */
  isObjectSelectionMode: boolean;
  /** Clip targeted by the active Object Selection session. */
  objectSelectionClipId: string | null;
  /** Effect id if selection is scoped to an effect mask bag; null for clip-level. */
  objectSelectionEffectId: string | null;
  /** Called by MaskEditor when the AI button is clicked. */
  enterObjectSelectionMode: (clipId: string, effectId?: string) => void;
  /** Called by the overlay on Confirm or Cancel. */
  exitObjectSelectionMode: () => void;
}

const MaskDrawingContext = createContext<MaskDrawingContextValue>({
  isDrawingMode: false,
  drawingTarget: null,
  enterDrawingMode: () => {},
  exitDrawingMode: () => {},
  activeMaskTarget: null,
  setActiveMaskTarget: () => {},
  isMaskDragging: false,
  setMaskDragging: () => {},
  isObjectSelectionMode: false,
  objectSelectionClipId: null,
  objectSelectionEffectId: null,
  enterObjectSelectionMode: () => {},
  exitObjectSelectionMode: () => {},
});

export const MaskDrawingProvider: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const dispatch = useEngineDispatch();
  const activeTool = useEngineSelector((s) => s.ui?.activeTool ?? "select");
  const [isDrawingMode, setIsDrawingMode] = useState(false);
  const [drawingTarget, setDrawingTarget] = useState<MaskDrawingTarget | null>(null);
  const [activeMaskTarget, setActiveMaskTarget] = useState<MaskDrawingTarget | null>(null);
  const [isMaskDragging, setIsMaskDragging] = useState(false);

  const [isObjectSelectionMode, setIsObjectSelectionMode] = useState(false);
  const [objectSelectionClipId, setObjectSelectionClipId] = useState<string | null>(null);
  const [objectSelectionEffectId, setObjectSelectionEffectId] = useState<string | null>(null);

  const enterDrawingMode = useCallback((target?: MaskDrawingTarget) => {
    setDrawingTarget(target ?? null);
    setIsDrawingMode(true);
    dispatch(setTool("pen"));
  }, [dispatch]);
  const exitDrawingMode = useCallback(() => {
    setIsDrawingMode(false);
    setDrawingTarget(null);
    if (activeTool === "pen") dispatch(setTool("select"));
  }, [activeTool, dispatch]);

  useEffect(() => {
    if (isDrawingMode && activeTool !== "pen") {
      setIsDrawingMode(false);
      setDrawingTarget(null);
    }
  }, [activeTool, isDrawingMode]);
  const setActiveMaskTargetSafe = useCallback(
    (target: MaskDrawingTarget | null) => setActiveMaskTarget(target),
    []
  );
  const setMaskDragging = useCallback((v: boolean) => setIsMaskDragging(v), []);

  const enterObjectSelectionMode = useCallback((clipId: string, effectId?: string) => {
    setObjectSelectionClipId(clipId);
    setObjectSelectionEffectId(effectId ?? null);
    setIsObjectSelectionMode(true);
  }, []);

  const exitObjectSelectionMode = useCallback(() => {
    setIsObjectSelectionMode(false);
    setObjectSelectionClipId(null);
    setObjectSelectionEffectId(null);
  }, []);

  return (
    <MaskDrawingContext.Provider
      value={{
        isDrawingMode,
        drawingTarget,
        enterDrawingMode,
        exitDrawingMode,
        activeMaskTarget,
        setActiveMaskTarget: setActiveMaskTargetSafe,
        isMaskDragging,
        setMaskDragging,
        isObjectSelectionMode,
        objectSelectionClipId,
        objectSelectionEffectId,
        enterObjectSelectionMode,
        exitObjectSelectionMode,
      }}
    >
      {children}
    </MaskDrawingContext.Provider>
  );
};

export const useMaskDrawing = () => useContext(MaskDrawingContext);
