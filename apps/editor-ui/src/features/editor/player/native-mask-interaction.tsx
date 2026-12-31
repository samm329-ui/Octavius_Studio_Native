"use client";

import { useEffect, useRef, type ReactNode } from "react";
import { listenNativeEvent } from "../bridge/native-event-bridge";
import { invokeNative } from "../bridge/native-invoke";
import type { NativeOverlay } from "../scene/guides/native-overlay-geometry";
import { maskHitTarget, readNativeMaskGeometry } from "./native-mask-overlay-geometry";

interface NativePointer {
  session: string;
  phase: "down" | "doubleDown" | "move" | "up" | "cancel";
  x: number;
  y: number;
  alt: boolean;
  shift: boolean;
  ctrl: boolean;
}

// Serialize ownership changes across mount/unmount, including React strict mode.
let inputQueue: Promise<unknown> = Promise.resolve();
function setInputSession(session: string | null) {
  inputQueue = inputQueue.catch(() => {}).then(() => invokeNative("octavius_preview_surface_mask_input", { session }));
  return inputQueue;
}
function cancelInputSession(session: string) {
  inputQueue = inputQueue.catch(() => {}).then(() => invokeNative("octavius_preview_surface_mask_input", { session, cancel: true }));
  return inputQueue;
}

/** The editor owns the SVG geometry and handlers. Native presents its geometry
 * and owns capture; events are delivered back to those existing handlers. */
export function NativeMaskInteraction({ children, width, height, onGeometry }: {
  children: ReactNode;
  width: number;
  height: number;
  onGeometry: (overlay: NativeOverlay | null) => void;
}) {
  const host = useRef<HTMLDivElement>(null);
  const geometryCallback = useRef(onGeometry);
  geometryCallback.current = onGeometry;

  useEffect(() => {
    const element = host.current;
    if (!element) return;
    let frame = 0;
    let signature = "";
    const update = () => {
      frame = 0;
      const root = element.querySelector<SVGSVGElement>("svg.mask-overlay-svg, svg[data-preview-drawing]");
      const overlay = root ? readNativeMaskGeometry(root, width, height) : null;
      const next = JSON.stringify(overlay);
      if (signature !== next) { signature = next; geometryCallback.current(overlay); }
    };
    const schedule = () => { if (!frame) frame = requestAnimationFrame(update); };
    const observer = new MutationObserver(schedule);
    observer.observe(element, { subtree: true, childList: true, attributes: true, characterData: true });
    const resize = new ResizeObserver(schedule);
    resize.observe(element);
    schedule();
    return () => {
      observer.disconnect(); resize.disconnect();
      if (frame) cancelAnimationFrame(frame);
      geometryCallback.current(null);
    };
  }, [width, height]);

  useEffect(() => {
    const element = host.current;
    if (!element) return;
    const session = crypto.randomUUID();
    let pressed = false;
    let start: { x: number; y: number; target: Element; detail: number } | null = null;
    const cancel = (release = true) => {
      if (!pressed) return;
      pressed = false; start = null;
      if (release) void cancelInputSession(session).catch(() => {});
      window.dispatchEvent(new Event("octavius-mask-input-cancel"));
      const drawing = element.querySelector<SVGSVGElement>("svg[data-preview-drawing]");
      drawing?.dispatchEvent(new PointerEvent("pointercancel", { bubbles: true, pointerId: 1 }));
    };
    const off = listenNativeEvent<NativePointer>("octavius://preview-mask-pointer", (event) => {
      if (event.session !== session) return;
      if (event.phase === "cancel") { cancel(false); return; }
      const root = element.querySelector<SVGSVGElement>("svg.mask-overlay-svg, svg[data-preview-drawing]");
      if (!root) return;
      const rect = root.getBoundingClientRect();
      if (!rect.width || !rect.height) return;
      const dpr = window.devicePixelRatio || 1;
      const x = event.x / dpr, y = event.y / dpr;
      const options = { bubbles: true, cancelable: true, clientX: x, clientY: y,
        button: 0, buttons: event.phase === "up" ? 0 : pressed ? 1 : 0,
        altKey: event.alt, shiftKey: event.shift, ctrlKey: event.ctrl };
      const drawing = root.hasAttribute("data-preview-drawing");
      const pen = root.hasAttribute("data-mask-drawing");
      if (event.phase === "down" || event.phase === "doubleDown") {
        const target = drawing || pen ? root : maskHitTarget(root, x, y);
        pressed = true;
        start = { x, y, target, detail: event.phase === "doubleDown" ? 2 : 1 };
        target.dispatchEvent(drawing ? new PointerEvent("pointerdown", { ...options, buttons: 1, pointerId: 1, pointerType: "mouse" })
          : new MouseEvent("mousedown", { ...options, buttons: 1, detail: start.detail }));
      } else if (event.phase === "move") {
        if (drawing) root.dispatchEvent(new PointerEvent("pointermove", { ...options, pointerId: 1, pointerType: "mouse" }));
        else (pressed && !pen ? window : root).dispatchEvent(new MouseEvent("mousemove", options));
      } else if (event.phase === "up" && pressed) {
        pressed = false;
        if (drawing) root.dispatchEvent(new PointerEvent("pointerup", { ...options, pointerId: 1, pointerType: "mouse" }));
        else {
          (pen ? root : window).dispatchEvent(new MouseEvent("mouseup", options));
          if (start && Math.hypot(x - start.x, y - start.y) < 4) {
            start.target.dispatchEvent(new MouseEvent("click", { ...options, detail: start.detail }));
            if (start.detail === 2) start.target.dispatchEvent(new MouseEvent("dblclick", { ...options, detail: 2 }));
          }
        }
        start = null;
      }
    });
    if (off) void setInputSession(session).catch(error => console.warn("Native mask input unavailable", error));
    const onBlur = () => cancel();
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && pressed) { event.preventDefault(); event.stopImmediatePropagation(); cancel(); }
    };
    window.addEventListener("blur", onBlur);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      cancel(); off?.(); window.removeEventListener("blur", onBlur);
      window.removeEventListener("keydown", onKeyDown, true);
      if (off) void setInputSession(null).catch(() => {});
    };
  }, []);

  return <div ref={host} aria-hidden="true" style={{ position: "absolute", inset: 0, opacity: 0, pointerEvents: "none" }}>{children}</div>;
}
