import { useEffect, useState } from "react";
import { invokeNative } from "../bridge/native-invoke";
import { engineStore, type Project } from "../engine/engine-core";
import { getNativeTransport, subscribeNativeTransport } from "../player/native-transport";
import type { NativeRenderedFrame } from "../player/native-preview-driver";
import { interactivePreviewSize } from "./interactive-preview-size";

function contentChanged(a: Project, b: Project): boolean {
  return a.clips !== b.clips || a.tracks !== b.tracks ||
    a.sequences !== b.sequences || a.transitions !== b.transitions ||
    a.keyframesByClip !== b.keyframesByClip || a.effects !== b.effects ||
    a.mediaAssets !== b.mediaAssets || a.fonts !== b.fonts ||
    a.globalGrading !== b.globalGrading || a.background !== b.background;
}

/**
 * A bounded native-rendered still for tools whose handles must be above the
 * native child window. Playback remains owned by Rust. Requests are private
 * inspection renders and never seek or cancel the program presenter.
 */
export function InteractivePreviewFrame({ width, height }: { width: number; height: number }) {
  const [pixels, setPixels] = useState<string | null>(null);
  useEffect(() => {
    let disposed = false;
    let pending = false;
    let dirty = true;
    let contentVersion = 0;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let lastStart = -Infinity;
    const [outputWidth, outputHeight] = interactivePreviewSize(width, height);
    let previous = engineStore.getState();
    let lastTime = getNativeTransport()?.playhead_ms ?? previous.ui.playheadTime;
    const schedule = () => {
      if (disposed || pending || timer !== undefined || !dirty) return;
      timer = setTimeout(() => {
        timer = undefined;
        if (disposed) return;
        dirty = false;
        pending = true;
        lastStart = performance.now();
        const version = contentVersion;
        const timeMs = getNativeTransport()?.playhead_ms ?? engineStore.getState().ui.playheadTime;
        const request = invokeNative<NativeRenderedFrame>("octavius_render_frame", {
          timeMs, width: outputWidth, height: outputHeight, reason: "editor-overlay-preview",
        });
        if (!request) { pending = false; return; }
        void request.then((frame) => {
          if (!disposed && version === contentVersion && frame.png_base64) {
            setPixels("data:image/png;base64," + frame.png_base64);
          }
        }, () => {
          if (!disposed) dirty = true;
        }).finally(() => {
          pending = false;
          schedule();
        });
      }, Math.max(0, 100 - (performance.now() - lastStart)));
    };
    const changed = () => { dirty = true; schedule(); };
    const offStore = engineStore.subscribe((next) => {
      if (contentChanged(previous, next)) { contentVersion++; changed(); }
      if (next.ui.playheadTime !== previous.ui.playheadTime) changed();
      previous = next;
    }, { name: "interactive-preview" });
    const offTransport = subscribeNativeTransport((transport) => {
      if (transport.playhead_ms !== lastTime) {
        lastTime = transport.playhead_ms;
        changed();
      }
    });
    schedule();
    return () => {
      disposed = true;
      if (timer !== undefined) clearTimeout(timer);
      offStore();
      offTransport();
    };
  }, [width, height]);
  return pixels ? <img data-interactive-preview-frame="" alt="" draggable={false} src={pixels}
    style={{ position: "absolute", inset: 0, width: "100%", height: "100%", pointerEvents: "none" }} /> : null;
}
