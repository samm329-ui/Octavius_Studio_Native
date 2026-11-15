import { X } from "lucide-react";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { dispatch } from "../../utils/events";
import { ADD_ANIMATION } from "../../store/use-store";
import { useEngineSelector } from "../../engine/engine-provider";
import { selectActiveClip, selectCanvasSize } from "../../engine/selectors";
import useStore from "../../store/use-store";
import { Animation, presets } from "../../player/animated";
import React, { useRef } from "react";
import useLayoutStore from "../../store/use-layout-store";
import useClickOutside from "../../hooks/useClickOutside";
import { Easing } from "remotion";
import { PresetName } from "../../player/animated/presets";
import { ensureKeyframesInjected } from "../../player/animated/css-keyframes";
import { ScrollArea } from "@/components/ui/scroll-area";
import { AnimationDuration } from "../common/animation-duration";
import { updateDetails } from "../../engine";
import { dispatchEditorCommand } from "../../bridge/dispatch-facade";

// Map preset names to the CSS keyframe name registered in
// `css-keyframes.ts`. When a preset has an empty `previewUrl` we render
// a live-CSS-keyframe preview tile in the panel instead of a static
// remote image.
const KEYFRAME_FOR_PRESET: Record<string, string> = {
  rotateIn: "anim-rotate",
  rotateOut: "anim-rotate",
  flipIn: "anim-flip",
  flipOut: "anim-flip",
  popIn: "anim-pop-bounce",
  popOut: "anim-pop-bounce",
  handwritingIn: "anim-handwriting",
  handwritingOut: "anim-handwriting",
  shakeHorizontalIn: "anim-shake-x",
  shakeHorizontalOut: "anim-shake-x",
  shakeVerticalIn: "anim-shake-y",
  shakeVerticalOut: "anim-shake-y",
};

const PHASE_FOR_PRESET: Record<string, "in" | "out" | "loop"> = {
  // Map the In / Out / Loop intent onto a phase for the keyframe
  // preview animation. Loop presets already have their own keyframe
  // names; everything else is driven by the helper above.
};

function getKeyframeFor(presetKey: string): string | null {
  return KEYFRAME_FOR_PRESET[presetKey] ?? null;
}

export const createPresetButtons = (
  filter: (key: string) => boolean,
  type: "in" | "out" | "loop",
  activeIds: string[],
  animationType: "text" | "media",
  trackItemsMap: any
) => {
  // Make sure the CSS keyframes for our shortcuts are in the document
  // so the live preview tile can actually animate.
  if (typeof window !== "undefined") {
    ensureKeyframesInjected();
  }

  const filteredKeys = Object.keys(presets).filter(filter);

  return filteredKeys.map((presetKey) => {
    const preset = presets[presetKey as "scaleIn"];

    if (
      animationType === "media" &&
      preset.property?.toLowerCase().includes("text")
    )
      return null;

    const keyframeName = getKeyframeFor(presetKey);
    const hasImagePreview = !!preset.previewUrl;

    const livePreviewStyle: React.CSSProperties | undefined =
      !hasImagePreview && keyframeName
        ? {
            // The live preview shows text with the animation applied
            // so the user can see exactly what the animation does.
            width: "60px",
            height: "60px",
            borderRadius: "8px",
            background: "#1a1a2e",
            color: "white",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            fontSize: "13px",
            fontWeight: 600,
            letterSpacing: "0.5px",
            animationName: keyframeName,
            animationDuration:
              type === "loop" ? "1.2s" : `${Math.max(250, Math.min(1200, type === "in" ? 700 : 700))}ms`,
            animationTimingFunction: type === "loop" ? "ease-in-out" : "ease-out",
            animationIterationCount: type === "loop" ? "infinite" : 1,
            animationDirection: type === "out" ? "reverse" : "normal",
            animationFillMode: "both",
            willChange: "transform, opacity",
          }
        : {
            backgroundImage: `url(${preset.previewUrl})`,
            backgroundSize: "cover" as const,
            width: "60px",
            height: "60px",
            borderRadius: "8px",
          };

    let borderColor = "";
    if (trackItemsMap) {
      const currentItem = trackItemsMap[activeIds[0]];
      const animations = currentItem?.animations;

      const isSelected = ["in", "out", "loop"].some(
        (animType) => animations?.[animType]?.name === presetKey
      );

      if (isSelected) {
        borderColor = "border-[#006239]";
      }
    }

    return (
      <div
        key={presetKey}
        className={`flex cursor-pointer flex-col gap-2 text-center text-xs text-muted-foreground items-center justify-center border ${borderColor}`}
        onClick={() =>
          applyAnimation(
            presetKey as PresetName,
            type,
            activeIds,
            trackItemsMap
          )
        }
      >
        <div style={livePreviewStyle} draggable={false}>
          {!hasImagePreview && "Abc"}
        </div>
        <div>{preset.name}</div>
      </div>
    );
  });
};

const applyAnimation = (
  presetName: PresetName,
  type: "in" | "out" | "loop",
  activeIds: string[],
  trackItemsMap: any
) => {
  if (!activeIds.length) {
    console.warn("No active ID to apply the animation to.");
    return;
  }
  const presetAnimation: any = presets[presetName];
  const composition: Animation[] = [presetAnimation];
  if (presetName.includes("rotate") && presetName.includes("In"))
    composition.push(presets.scaleIn);
  else if (presetName.includes("shake") && presetName.includes("In")) {
    const shakeMovX = trackItemsMap[activeIds[0]].details.width / 6;
    const shakeMovY = trackItemsMap[activeIds[0]].details.height / 6;
    composition[0].from = presetName.includes("Horizontal")
      ? shakeMovX
      : shakeMovY;
    composition[0].to = presetName.includes("Horizontal")
      ? -shakeMovX
      : -shakeMovY;
    composition.push({
      property: "scale",
      from: 2,
      to: 1,
      durationInFrames: 30,
      ease: Easing.ease,
      previewUrl: "https://cdn.designcombo.dev/animations/ScaleIn.webp",
      name: "Scale"
    });
  } else if (presetName.includes("shake") && presetName.includes("Out")) {
    const shakeMovX = trackItemsMap[activeIds[0]].details.width / 6;
    const shakeMovY = trackItemsMap[activeIds[0]].details.height / 6;
    composition[0].from = presetName.includes("Horizontal")
      ? -shakeMovX
      : -shakeMovY;
    composition[0].to = presetName.includes("Horizontal")
      ? shakeMovX
      : shakeMovY;
    composition.push({
      property: "scale",
      from: 1,
      to: 2,
      durationInFrames: 30,
      ease: Easing.ease,
      previewUrl: "https://cdn.designcombo.dev/animations/ScaleOut.webp",
      name: "Scale"
    });
  }
  dispatch(ADD_ANIMATION, {
    payload: {
      id: activeIds[0],
      animations: {
        [type]: {
          name: presetName,
          composition
        }
      }
    }
  });
};

const clearAnimation = (
  type: "in" | "out" | "loop",
  activeIds: string[]
) => {
  if (!activeIds.length) return;
  void dispatchEditorCommand(
    updateDetails(activeIds[0], {
      animations: { [type]: null },
    })
  );
};
export default function AnimationPicker({
  animationType = "media"
}: {
  animationType?: "text" | "media";
}) {
  const activeClip = useEngineSelector(selectActiveClip);
  const activeIds = activeClip ? [activeClip.id] : [];
  const trackItemsMap: Record<string, any> = activeClip ? { [activeClip.id]: activeClip } : {};
 
  const presetInButtons = createPresetButtons(
    (key) => key.includes("In"),
    "in",
    activeIds,
    animationType,
    trackItemsMap
  );
  const presetOutButtons = createPresetButtons(
    (key) => key.includes("Out"),
    "out",
    activeIds,
    animationType,
    trackItemsMap
  );
  const presetLoopButtons = createPresetButtons(
    (key) => key.includes("Loop"),
    "loop",
    activeIds,
    animationType,
    trackItemsMap
  );
  const { setFloatingControl } = useLayoutStore();
  const floatingRef = useRef<HTMLDivElement>(null);

  useClickOutside(floatingRef as React.RefObject<HTMLElement>, () =>
    setFloatingControl("")
  );
  return (
    <div
      ref={floatingRef}
      className="absolute left-full top-2 z-200 ml-2 w-56 bg-card p-0 border"
    >
      <div className="handle flex cursor-grab items-center justify-between px-4 py-3">
        <p className="text-sm font-bold">Animations</p>
        <div className="h-4 w-4" onClick={() => setFloatingControl("")}>
          <X className="h-3 w-3 cursor-pointer font-extrabold text-muted-foreground" />
        </div>
      </div>

      <Tabs defaultValue="in" className="w-full px-2">
        <TabsList className="grid w-full grid-cols-3">
          <TabsTrigger value="in">In</TabsTrigger>
          <TabsTrigger value="loop">Loop</TabsTrigger>
          <TabsTrigger value="out">Out</TabsTrigger>
        </TabsList>

        <TabsContent value="in">
          <ScrollArea className="h-[400px] w-full py-2">
            <div className="grid grid-cols-3 gap-2 py-4">
              <div
                className="flex cursor-pointer flex-col gap-2 text-center text-xs text-muted-foreground items-center justify-center border border-dashed border-white/20 hover:border-white/40 hover:text-white transition-colors"
                onClick={() => clearAnimation("in", activeIds)}
              >
                <div className="w-[60px] h-[60px] rounded-lg bg-zinc-800/50 flex items-center justify-center text-[18px]"><X className="h-4 w-4" strokeWidth={1.8} aria-hidden />
                </div>
                <div>None</div>
              </div>
              {presetInButtons}
            </div>
          </ScrollArea>
        </TabsContent>
        <TabsContent value="loop">
          <ScrollArea className="h-[400px] w-full py-2">
            <div className="grid grid-cols-3 gap-2 py-4">
              <div
                className="flex cursor-pointer flex-col gap-2 text-center text-xs text-muted-foreground items-center justify-center border border-dashed border-white/20 hover:border-white/40 hover:text-white transition-colors"
                onClick={() => clearAnimation("loop", activeIds)}
              >
                <div className="w-[60px] h-[60px] rounded-lg bg-zinc-800/50 flex items-center justify-center text-[18px]"><X className="h-4 w-4" strokeWidth={1.8} aria-hidden />
                </div>
                <div>None</div>
              </div>
              {presetLoopButtons}
            </div>
          </ScrollArea>
        </TabsContent>
        <TabsContent value="out">
          <ScrollArea className="h-[400px] w-full py-2">
            <div className="grid grid-cols-3 gap-2 py-4">
              <div
                className="flex cursor-pointer flex-col gap-2 text-center text-xs text-muted-foreground items-center justify-center border border-dashed border-white/20 hover:border-white/40 hover:text-white transition-colors"
                onClick={() => clearAnimation("out", activeIds)}
              >
                <div className="w-[60px] h-[60px] rounded-lg bg-zinc-800/50 flex items-center justify-center text-[18px]"><X className="h-4 w-4" strokeWidth={1.8} aria-hidden />
                </div>
                <div>None</div>
              </div>
              {presetOutButtons}
            </div>
          </ScrollArea>
        </TabsContent>
      </Tabs>
      <AnimationDuration />
    </div>
  );
}
