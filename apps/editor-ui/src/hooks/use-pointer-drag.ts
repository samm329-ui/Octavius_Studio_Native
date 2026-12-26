import React, { useState, useEffect, useCallback, useRef } from "react";
import type {
  IPointerDragData,
  IPointerDragOptions,
  IPointerDragReturnWithState,
  IPointerDragReturnWithoutState,
} from "./use-pointer-drag-types";

export type {
  IPointerDragEvents,
  IPointerDragReturnBase,
  IPointerDragReturnWithState,
  IPointerDragReturnWithoutState,
  IPointerDragData,
  IPointerDragOptions,
} from "./use-pointer-drag-types";

export function usePointerDrag<T>(
  options: IPointerDragOptions<T>
): unknown extends T
  ? IPointerDragReturnWithoutState
  : IPointerDragReturnWithState<T>;
export function usePointerDrag<T>(
  options: IPointerDragOptions<T>
): IPointerDragReturnWithoutState | IPointerDragReturnWithState<T> {
  const [dragState, setDragState] = useState<T | undefined>(undefined);
  const [isDragging, setIsDragging] = useState(false);
  const [isStarted, setIsStarted] = useState(false);

  const infoRef = useRef<{
    x: number;
    y: number;
    startedAt: number;
    dragging: boolean;
    initialEvent?: PointerEvent;
  }>({ x: 0, y: 0, startedAt: 0, dragging: false });
  const optionsRef = useRef(options);
  const dragStateRef = useRef(dragState);

  useEffect(() => {
    optionsRef.current = options;
  }, [options]);

  useEffect(() => {
    dragStateRef.current = dragState;
  }, [dragState]);

  useEffect(() => {
    if (!isStarted) {
      return;
    }

    const {
      stopPropagation = true,
      preventDefault = true,
      onClick,
      onStart,
      onMove,
      onEnd,
      onCancel,
      dragPredicate
    } = optionsRef.current;

    const getData = (e: PointerEvent): IPointerDragData<T> => {
      const { x: startX, y: startY, startedAt, initialEvent } = infoRef.current;

      const deltaX = e.clientX - startX;
      const deltaY = e.clientY - startY;

      return {
        x: e.clientX,
        y: e.clientY,
        state: dragStateRef.current!,
        setState: setDragState,
        deltaX,
        deltaY,
        startX,
        startY,
        startedAt,
        initialEvent,
        distance: Math.sqrt(Math.pow(deltaX, 2) + Math.pow(deltaY, 2)),
        event: e
      };
    };

    const handleEvent = (e: PointerEvent) => {
      if (preventDefault) e.preventDefault();
      if (stopPropagation) e.stopPropagation();
    };

    let lastPointerEvent = infoRef.current.initialEvent;
    const handleMove = (e: PointerEvent) => {
      lastPointerEvent = e;
      const data = getData(e);

      if (!infoRef.current.dragging) {
        if (!dragPredicate || dragPredicate(data)) {
          handleEvent(e);
          infoRef.current.dragging = true;
          onStart?.(data);
        }
      } else {
        handleEvent(e);
        onMove?.(data);
      }
    };

    const handleCancel = (e: PointerEvent) => {
      // Touch interrupted (OS gesture, pointer leaves window, power button).
      // Without this the shared primitive pins `isStarted=true` and the window
      // keeps swallowing pointermove forever.
      const data = infoRef.current.initialEvent ? getData(e) : undefined;
      if (infoRef.current.dragging && data !== undefined) {
        if (onCancel) onCancel(data);
        else onEnd?.(data);
      }
      infoRef.current.dragging = false;
      setDragState(undefined);
      setIsDragging(false);
      setIsStarted(false);
    };

    const handleEscape = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || !onCancel || !infoRef.current.dragging || !lastPointerEvent) return;
      e.preventDefault();
      e.stopPropagation();
      if (onCancel) onCancel(getData(lastPointerEvent));
      infoRef.current.dragging = false;
      setDragState(undefined);
      setIsDragging(false);
      setIsStarted(false);
    };

    const handleUp = (e: PointerEvent) => {
      const data = getData(e);
      if (infoRef.current.dragging) {
        handleEvent(e);
        onEnd?.(data);
      } else {
        onClick?.(data);
      }

      infoRef.current.dragging = false;
      setDragState(undefined);
      setIsDragging(false);
      setIsStarted(false);
    };

    document.addEventListener("pointermove", handleMove);
    document.addEventListener("pointerup", handleUp);
    document.addEventListener("pointercancel", handleCancel);
    if (onCancel) document.addEventListener("keydown", handleEscape, true);

    return () => {
      document.removeEventListener("pointermove", handleMove);
      document.removeEventListener("pointerup", handleUp);
      document.removeEventListener("pointercancel", handleCancel);
      if (onCancel) document.removeEventListener("keydown", handleEscape, true);
    };
  }, [isStarted]);

  const startDragging = useCallback(
    (state?: T) => {
      setDragState(state);
      setIsStarted(true);
      setIsDragging(true);
      // Initialize a complete gesture record — the first `deltaX/deltaY` read
      // after this call measured from a stale origin otherwise. Programmatic
      // starts carry no pointer position; zero is the honest origin.
      const now = Date.now();
      infoRef.current = {
        x: 0,
        y: 0,
        startedAt: now,
        dragging: true,
      };
    },
    [setDragState, setIsStarted, setIsDragging]
  );

  const dragProps = useCallback(
    (state?: T) => {
      return {
        onPointerDown: (e: React.PointerEvent) => {
          setDragState(state);
          setIsStarted(true);
          setIsDragging(true);
          const now = Date.now();
          infoRef.current = {
            x: e.clientX,
            y: e.clientY,
            startedAt: now,
            dragging: false,
            initialEvent: e.nativeEvent
          };

          if (optionsRef.current.pointerDownPreventDefault) {
            e.preventDefault();
          }

          if (optionsRef.current.pointerDownStopPropagation) {
            e.stopPropagation();
          }

          optionsRef.current.onBeforeStart?.({
            x: e.clientX,
            y: e.clientY,
            state: state!,
            setState: setDragState,
            deltaX: 0,
            deltaY: 0,
            startX: e.clientX,
            startY: e.clientY,
            startedAt: now,
            initialEvent: e.nativeEvent,
            distance: 0,
            event: e.nativeEvent
          });
        }
      };
    },
    [setDragState, setIsStarted]
  );

  return {
    startDragging,
    dragState,
    isDragging,
    dragProps
  } as IPointerDragReturnWithState<T> | IPointerDragReturnWithoutState;
}
