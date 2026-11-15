/**
 * useLayoutStore - Compatibility wrapper
 * Now uses engine store instead of Zustand
 */

import { useMemo, useCallback } from "react";
import { useLayoutState, useEngineSelector, selectActiveClip } from "../engine";
import { setLayout as setLayoutCmd, setCropTarget as setCropTargetCmd, setSelection as setSelectionCmd, setWorkspace as setWorkspaceCmd } from "../engine/commands";
import { dispatchEditorCommand } from "../bridge/dispatch-facade";

export function useLayoutStore() {
  const state = useLayoutState();
  const activeClip = useEngineSelector(selectActiveClip);

  const setCropTarget = useCallback((target: string | null) => {
    void dispatchEditorCommand(setCropTargetCmd(target));
  }, []);

  const setActiveMenuItem = useCallback((activeMenuItem: string | null) => {
    void dispatchEditorCommand(setLayoutCmd({ activeMenuItem }));
  }, []);

  const setShowVideoScopes = useCallback((showVideoScopes: boolean) => {
    void dispatchEditorCommand(setLayoutCmd({ showVideoScopes }));
  }, []);

  const setWorkspace = useCallback((workspace: "edit" | "color" | "audio" | "agenting") => {
    void dispatchEditorCommand(setWorkspaceCmd(workspace));
  }, []);
  
  const setShowMenuItem = useCallback((showMenuItem: boolean) => {
    void dispatchEditorCommand(setLayoutCmd({ showMenuItem }));
  }, []);
  
  const setShowControlItem = useCallback((showControlItem: boolean) => {
    void dispatchEditorCommand(setLayoutCmd({ showControlItem }));
  }, []);
  
  const setShowToolboxItem = useCallback((showToolboxItem: boolean) => {
    void dispatchEditorCommand(setLayoutCmd({ showToolboxItem }));
  }, []);
  
  const setActiveToolboxItem = useCallback((activeToolboxItem: string | null) => {
    void dispatchEditorCommand(setLayoutCmd({ activeToolboxItem }));
  }, []);
  
  const setFloatingControl = useCallback((floatingControl: string | null) => {
    void dispatchEditorCommand(setLayoutCmd({ floatingControl }));
  }, []);
  
  const setDrawerOpen = useCallback((drawerOpen: boolean) => {
    void dispatchEditorCommand(setLayoutCmd({ drawerOpen }));
  }, []);
  
  const setControItemDrawerOpen = useCallback((controItemDrawerOpen: boolean) => {
    void dispatchEditorCommand(setLayoutCmd({ controItemDrawerOpen }));
  }, []);
  
  const setTypeControlItem = useCallback((typeControlItem: string) => {
    void dispatchEditorCommand(setLayoutCmd({ typeControlItem }));
  }, []);
  
  const setLabelControlItem = useCallback((labelControlItem: string) => {
    void dispatchEditorCommand(setLayoutCmd({ labelControlItem }));
  }, []);
  
  const setTrackItem = useCallback((item: any) => {
    if (item?.id) {
      void dispatchEditorCommand(setSelectionCmd([item.id]));
    } else {
      void dispatchEditorCommand(setSelectionCmd([]));
    }
  }, []);

  const trackItem = useMemo(() => {
    if (!activeClip) return null;
    return { ...activeClip, id: activeClip.id, details: activeClip.details } as any;
  }, [activeClip]);
  
  return useMemo(() => ({
    ...state,
    trackItem,
    setCropTarget,
    setActiveMenuItem,
    setShowMenuItem,
    setShowControlItem,
    setShowToolboxItem,
    setActiveToolboxItem,
    setFloatingControl,
    setDrawerOpen,
    setTrackItem,
    setControItemDrawerOpen,
    setTypeControlItem,
    setLabelControlItem,
    setShowVideoScopes,
    setWorkspace,
  }), [
    state,
    trackItem,
    setCropTarget,
    setActiveMenuItem,
    setShowMenuItem,
    setShowControlItem,
    setShowToolboxItem,
    setActiveToolboxItem,
    setFloatingControl,
    setDrawerOpen,
    setTrackItem,
    setControItemDrawerOpen,
    setTypeControlItem,
    setLabelControlItem,
    setShowVideoScopes,
    setWorkspace,
  ]);
}

export default useLayoutStore;