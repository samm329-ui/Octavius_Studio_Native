"use client";

/**
 * editor-notice.tsx — in-app notice + prompt dialogs.
 *
 * Replaces window.alert/window.prompt/window.confirm, which freeze the main
 * thread and cannot be styled. Usage:
 *
 *   showEditorNotice("No clips found for X");            // informational
 *   const name = await promptEditorText("Rename clip", current);
 *   const ok = await confirmEditor("Clear all clips?");  // returns boolean
 *
 * The host must be mounted once (<EditorNoticeHost /> — menu-bar mounts it).
 */

import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { usePreviewOcclusion } from "./player/native-preview-occlusion";

type NoticeKind = "info" | "confirm" | "prompt";

interface NoticeRequest {
  id?: number;
  kind: NoticeKind;
  title: string;
  /** Prefill for prompt kind. */
  value?: string;
  resolve: (result: string | boolean) => void;
}

let queue: NoticeRequest[] = [];
let listeners = new Set<() => void>();
let seq = 0;

function emit(req: Omit<NoticeRequest, "id">): void {
  queue = [...queue, { ...req, id: ++seq }];
  for (const l of listeners) l();
}

export function showEditorNotice(title: string): void {
  emit({ kind: "info", title, resolve: () => {} });
}

export function confirmEditor(title: string): Promise<boolean> {
  return new Promise((resolve) => {
    emit({ kind: "confirm", title, resolve: (r) => resolve(r === true) });
  });
}

export function promptEditorText(title: string, initial: string): Promise<string | null> {
  return new Promise((resolve) => {
    emit({
      kind: "prompt",
      title,
      value: initial,
      resolve: (r) => resolve(typeof r === "string" ? r : null),
    });
  });
}

function dismiss(req: NoticeRequest, result: string | boolean): void {
  queue = queue.filter((q) => q !== req);
  req.resolve(result);
  for (const l of listeners) l();
}

function NoticeDialog({ req }: { req: NoticeRequest }) {
  const [value, setValue] = useState(req.value ?? "");
  const dialogSurface = usePreviewOcclusion<HTMLDivElement>();

  return (
    <div
      className="fixed inset-0 z-[10070] flex items-center justify-center bg-black/50"
      onClick={() => dismiss(req, req.kind === "confirm" ? false : req.kind === "prompt" ? "" : true)}
    >
      <div
        ref={dialogSurface}
        className="bg-popover border border-border rounded-lg shadow-2xl w-[340px] p-4 flex flex-col gap-3"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="text-xs font-medium">{req.title}</div>
        {req.kind === "prompt" && (
          <input
            autoFocus
            value={value}
            onChange={(e) => setValue(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") { e.preventDefault(); dismiss(req, value); }
              if (e.key === "Escape") dismiss(req, "");
            }}
            className="h-8 px-2 rounded border border-border bg-background text-xs focus:outline-none focus:ring-1 focus:ring-primary"
          />
        )}
        <div className="flex justify-end gap-2">
          {req.kind === "confirm" && (
            <>
              <button
                onClick={() => dismiss(req, false)}
                className="h-7 px-3 rounded border border-border text-xs hover:bg-white/10"
              >
                Cancel
              </button>
              <button
                onClick={() => dismiss(req, true)}
                className="h-7 px-3 rounded bg-primary text-primary-foreground text-xs hover:bg-primary/90"
              >
                Confirm
              </button>
            </>
          )}
          {req.kind === "prompt" && (
            <>
              <button
                onClick={() => dismiss(req, "")}
                className="h-7 px-3 rounded border border-border text-xs hover:bg-white/10"
              >
                Cancel
              </button>
              <button
                onClick={() => dismiss(req, value)}
                className="h-7 px-3 rounded bg-primary text-primary-foreground text-xs hover:bg-primary/90"
              >
                OK
              </button>
            </>
          )}
          {req.kind === "info" && (
            <button
              onClick={() => dismiss(req, true)}
              className="h-7 px-3 rounded bg-primary text-primary-foreground text-xs hover:bg-primary/90"
            >
              OK
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

export function EditorNoticeHost(): React.ReactElement | null {
  const [, setTick] = useState(0);
  useEffect(() => {
    const listener = () => setTick((t) => t + 1);
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
  }, []);

  if (typeof document === "undefined" || queue.length === 0) return null;
  const req = queue[queue.length - 1];

  return createPortal(
    <NoticeDialog key={req.id} req={req} />,
    document.body,
  );
}
