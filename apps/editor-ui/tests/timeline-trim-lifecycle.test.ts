import { test } from "node:test";
import assert from "node:assert/strict";
import { startClipTrimDrag } from "../src/features/editor/timeline/timeline-trim-handler";

function exercise(cancel: boolean) {
  const events = new EventTarget();
  const previous = { window: globalThis.window, raf: globalThis.requestAnimationFrame, cancel: globalThis.cancelAnimationFrame };
  const callbacks = new Map<number, FrameRequestCallback>();
  let next = 0;
  Object.assign(globalThis, {
    window: events,
    requestAnimationFrame: (cb: FrameRequestCallback) => { callbacks.set(++next, cb); return next; },
    cancelAnimationFrame: (id: number) => { callbacks.delete(id); },
  });
  const commands: unknown[] = [];
  try {
    startClipTrimDrag({
      clip: { id: "clip", trim: { from: 0, to: 1000 }, details: {} } as never,
      edge: "right", pixelsPerMs: 1,
      e: { clientX: 0, stopPropagation() {}, preventDefault() {} } as never,
      dispatch: (command) => commands.push(command),
    });
    events.dispatchEvent(Object.assign(new Event("mousemove"), { clientX: 100, shiftKey: false }));
    if (cancel) events.dispatchEvent(Object.assign(new Event("keydown", { cancelable: true }), { key: "Escape" }));
    else events.dispatchEvent(new Event("blur"));
    events.dispatchEvent(new Event("mouseup"));
    assert.equal(callbacks.size, 0);
    return commands;
  } finally {
    Object.assign(globalThis, { window: previous.window, requestAnimationFrame: previous.raf, cancelAnimationFrame: previous.cancel });
  }
}

test("blur flushes a pending trim only once", () => {
  assert.equal(exercise(false).length, 1);
});

test("escape discards the pending trim", () => {
  assert.equal(exercise(true).length, 0);
});
