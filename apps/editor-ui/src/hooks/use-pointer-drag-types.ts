import React from "react";

/** Event object to be applied on the target element: <div {...events} /> */
export interface IPointerDragEvents {
  onPointerDown(e: React.PointerEvent): void;
}

export interface IPointerDragReturnBase {
  /** True if constraints were met and the dragging is happening. */
  isDragging: boolean;
}

export interface IPointerDragReturnWithState<T> extends IPointerDragReturnBase {
  /** Function to be manually called when dragging begins. */
  startDragging(state: T): void;
  /** Returns props to apply on the target React node. */
  dragProps(state: T): IPointerDragEvents;
  /** Current drag state. Undefined if not moving. */
  dragState?: T;
}

export interface IPointerDragReturnWithoutState extends IPointerDragReturnBase {
  /** Function to be manually called when dragging begins. */
  startDragging(): void;
  /** Returns props to apply on the target React node. */
  dragProps(): IPointerDragEvents;
}

export interface IPointerDragData<T> {
  /** Current pointer horizontal position (clientX). */
  x: number;
  /** Current pointer vertical position (clientY). */
  y: number;
  /** clientX - startX. */
  deltaX: number;
  /** clientY - startY. */
  deltaY: number;
  /** Starting pointer horizontal position (clientX). */
  startX: number;
  /** Starting pointer vertical position (clientY). */
  startY: number;
  /** Distance between starting position and current position. */
  distance: number;
  /** Timestamp (UNIX; milliseconds) when pointerDown occurred. */
  startedAt: number;
  /** Current dragState. */
  state: T;
  /** Update dragState. */
  setState: React.Dispatch<React.SetStateAction<T | undefined>>;
  /** PointerEvent object from pointerDown. */
  initialEvent?: PointerEvent;
  /** PointerEvent object from current event. */
  event?: PointerEvent;
}

export interface IPointerDragOptions<T> {
  /** stopPropagation on move/up (not pointerDown). Default: true. */
  stopPropagation?: boolean;
  /** preventDefault on move/up (not pointerDown). Default: true. */
  preventDefault?: boolean;
  /** stopPropagation on pointerDown only. Default: false. */
  pointerDownStopPropagation?: boolean;
  /** preventDefault on pointerDown only. Default: false. */
  pointerDownPreventDefault?: boolean;
  onBeforeStart?(state: IPointerDragData<T>): void;
  /** Called if no dragging occurs. */
  onClick?(state: IPointerDragData<T>): void;
  /** Called when dragging begins. */
  onStart?(state: IPointerDragData<T>): void;
  /** Called when dragging continues. */
  onMove?(state: IPointerDragData<T>): void;
  /** Called when dragging ends. */
  onEnd?(state: IPointerDragData<T>): void;
  /** Optional rollback for pointer cancellation or Escape. Defaults to onEnd. */
  onCancel?(state: IPointerDragData<T>): void;
  /** Called during pointerMove; return true to begin dragging. */
  dragPredicate?(state: IPointerDragData<T>): boolean;
}
