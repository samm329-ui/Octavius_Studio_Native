import { Button } from "@/components/ui/button";
import {
  Popover,
  PopoverContent,
  PopoverTrigger
} from "@/components/ui/popover";

import { ChevronDown } from "lucide-react";

import { Label } from "@/components/ui/label";
import { useCallback, useEffect, useRef, useState } from "react";
import useLayoutStore from "../../store/use-layout-store";
import { useEngineSelector } from "../../engine/engine-provider";
import { selectActiveClip, selectCanvasSize } from "../../engine/selectors";
import { updateDetails, updateTransform } from "../../engine/commands";
import { dispatchEditorCommand, dispatchEditorCommands, submitOwnedNativeBatch } from "../../bridge/dispatch-facade";
import { invokeNative } from "../../bridge/native-invoke";
import type { RevisionFence } from "../../bridge/native-content-driver";
import type { EditorCommand } from "../../engine/engine-core";
import { toast } from "sonner";
import { planCaptionWordsEdit } from "./caption-words-edit";
import { groupCaptionItems } from "../floating-controls/caption-preset-picker";
import { debounce } from "lodash";
import { resolveCaptionEntry } from "../../../../lib/animation/alias";

const OPTIONS_LINES_PER_PAGE = [
  {
    label: "One",
    value: 1
  },
  {
    label: "Two",
    value: 2
  },

  {
    label: "Three",
    value: 3
  },

  {
    label: "Four",
    value: 4
  },

  {
    label: "Five",
    value: 5
  }
];

const OPTIONS_WORDS_PER_LINE = [
  {
    label: "Punctuation",
    value: "punctuationOrPause"
  },
  {
    label: "Time",
    value: "time"
  },
  {
    label: "Single Word",
    value: "singleWord"
  }
];

const OPTIONS_WORDS_IN_LINE = [
  {
    label: "Page",
    value: "page"
  },
  {
    label: "Line",
    value: "line"
  },
  {
    label: "Word",
    value: "word"
  }
];
const CaptionWords = ({
  handleModalAnimation,
  trackItem
}: {
  id: string;
  handleModalAnimation: (newState?: boolean) => void;
  trackItem: any;
}) => {
  const { setFloatingControl } = useLayoutStore();
  const activeClip = useEngineSelector(selectActiveClip);
  const size = useEngineSelector(selectCanvasSize);
  const allClips = useEngineSelector((p: any) => p.clips || {});

  const rawWidth = trackItem?.details.width as string | number | undefined;
  const elementWidth = Number(
    typeof rawWidth === "string" ? rawWidth.replace("px", "") : rawWidth || 0
  );

  const [captionsData, setCaptionsData] = useState<any[]>([]);
  const [captionItemIds, setCaptionItemIds] = useState<string[]>([]);
  const [topPosition, setTopPosition] = useState<string>(() => {
    const topValue = trackItem?.details.top;
    if (topValue === undefined) return "800";
    if (typeof topValue === "string") return topValue.replace("px", "");
    return String(topValue);
  });
  const [leftPosition, setLeftPosition] = useState<string>(() => {
    const leftValue = trackItem?.details.left;
    if (leftValue === undefined) {
      return String((size.width - elementWidth) / 2);
    }
    if (typeof leftValue === "string") return leftValue.replace("px", "");
    return String(leftValue);
  });
  const [data, setData] = useState<{
    linesPerCaption: number;
    wordsPerLine: string;
    captionsTransitions: string;
    showObject: string;
  }>({
    linesPerCaption: trackItem?.details?.linesPerCaption || 2,
    wordsPerLine: trackItem?.details?.wordsPerLine || "punctuationOrPause",
    captionsTransitions: "none",
    showObject: trackItem?.details?.showObject || "page"
  });

  const popoverRef = useRef<HTMLDivElement | null>(null);
  const groupingRequest = useRef(0);

  useEffect(() => {
    const trackItemsMap: Record<string, any> = {};
    for (const [id, clip] of Object.entries(allClips)) {
      if ((clip as any)?.type === "caption") {
        trackItemsMap[id] = clip;
      }
    }
    const groupedCaptions = groupCaptionItems(trackItemsMap);

    const currentGroupItems = groupedCaptions[trackItem?.metadata?.sourceUrl];
    setCaptionItemIds((currentGroupItems ?? []).map((item) => item.id));
    setCaptionsData(currentGroupItems ?? []);
  }, [allClips, trackItem]);

  useEffect(() => {
    const handleClick = (event: Event) => {
      if (
        popoverRef.current &&
        event.target instanceof Node &&
        !popoverRef.current.contains(event.target)
      ) {
        handleModalAnimation(false);
      }
    };

    document.addEventListener("mousedown", handleClick);
    return () => {
      document.removeEventListener("mousedown", handleClick);
    };
  }, []);

  const onChange = ({ type, value }: { type: string; value: any }) => {
    const request = ++groupingRequest.current;
    const plan = planCaptionWordsEdit(type, value, captionsData);
    if (plan.kind === "noop") return;
    // Local UI mirrors only edits that actually have a plan: an unknown type
    // must not change the displayed value while dispatching nothing.
    setData({ ...data, [type]: value });
    // A plain detail edit on every existing caption stays in place: the old
    // delete-and-re-add destroyed clip identity, effects and undo.
    if (plan.kind === "in-place") {
      void dispatchEditorCommands(
        plan.patches.map((patch) => updateDetails(patch.id, patch.details)),
      );
      return;
    }
    const clipIds = captionsData.map((caption) => caption.id);
    if (plan.type === "linesPerCaption") {
      void (async () => {
        try {
          const pending = invokeNative<{ fence: RevisionFence; command: EditorCommand }>(
            "octavius_caption_measure_plan", { clipIds, linesPerCaption: plan.linesPerCaption },
          );
          const result = pending && await pending;
          if (!result) throw new Error("Native typography is unavailable.");
          if (request !== groupingRequest.current) return;
          const applied = await submitOwnedNativeBatch([result.command], result.fence);
          if (applied.status !== "committed") throw new Error("Captions changed or grouping was rejected. Try again.");
        } catch (error) {
          if (request !== groupingRequest.current) return;
          setData((previous) => ({ ...previous, linesPerCaption: trackItem?.details?.linesPerCaption || 2 }));
          toast.error(error instanceof Error ? error.message : String(error));
        }
      })();
    } else {
      void dispatchEditorCommand({
        type: "REGROUP_CAPTIONS",
        payload: { clipIds, mode: plan.wordsPerLine },
      });
    }
  };

  const handleSetPosition = useCallback(
    debounce((left: number, top: number) => {
      captionsData.forEach((item) => {
        // Facade-routed: the native preview only reflects caption moves that
        // reach the Rust store; a direct engineStore write moves the timeline
        // item but leaves the rendered frame in place.
        void dispatchEditorCommand(updateTransform(item.id, { x: left, y: top }));
      });
    }, 200),
    [captionsData]
  );

  const handlePresetPosition = (
    position: "left" | "center" | "right" | "up" | "middle" | "down"
  ) => {
    let left = 0;
    let top = 0;
    const elementHeight = trackItem?.details.height || 0;
    switch (position) {
      case "left":
        left = size.width * 0.1;
        // Keep current vertical position
        top = parseFloat(topPosition) || 0;
        break;
      case "center":
        left = (size.width - elementWidth) / 2;
        // Keep current vertical position
        top = parseFloat(topPosition) || 0;
        break;
      case "right":
        left = size.width * 0.9 - elementWidth;
        // Keep current vertical position
        top = parseFloat(topPosition) || 0;
        break;
      case "up":
        // Keep current horizontal position
        left = parseFloat(leftPosition) || 0;
        top = size.height * 0.1;
        break;
      case "middle":
        // Keep current horizontal position
        left = parseFloat(leftPosition) || 0;
        top = size.height / 2 - elementHeight / 2;
        break;
      case "down":
        // Keep current horizontal position
        left = parseFloat(leftPosition) || 0;
        top = size.height * 0.9 - elementHeight;
        break;
    }

    setTopPosition(String(top));
    setLeftPosition(String(left));
    handleSetPosition(left, top);
  };

  const animationOptions: { key: string; label: string }[] = [
    { key: "none", label: "None" },
    { key: "fade-in-full", label: "Fade" },
    { key: "scale-up-0", label: "Scale" },
    { key: "translate-x", label: "Slide" },
    { key: "scale-up-08", label: "Zoom" },
    { key: "scale-down-12", label: "Pop" },
    { key: "jump", label: "Jump" },
    { key: "pulse", label: "Pulse" }
  ];

  const [selectedOptions, setSelectedOptions] = useState<string[]>([]);

  function toggleOption(option: string) {
    setSelectedOptions((prev) => {
      let newOptions: string[];
      if (prev.includes(option)) {
        newOptions = [];
      } else {
        newOptions = [option];
      }

      const animationString = newOptions.length > 0 ? newOptions[0] : "none";
      selectAnimation(animationString);

      return newOptions;
    });
  }

  const selectAnimation = (animation: string) => {
    // TXT-002: write the canonical animations shape (read by the dock
    // Animations sections, the player and the Rust renderer) instead of
    // the legacy flat `details.animation` string, which no live renderer
    // consumed. Legacy dropdown keys resolve through the shared alias
    // table; timing fields (animDurationMs etc.) are left untouched.
    const resolved = animation === "none" ? null : resolveCaptionEntry(animation);
    const animations = resolved
      ? { in: { name: resolved }, out: null, loop: null }
      : { in: null, out: null, loop: null };
    const payload = captionItemIds.reduce((acc, id) => {
      return {
        ...acc,
        [id]: {
          details: {
            animations
          }
        }
      };
    }, {});
    Object.entries(payload).forEach(([clipId, update]) => {
      if ((update as any)?.details) {
        // Facade-routed so the animation change reaches the native preview.
        void dispatchEditorCommand(updateDetails(clipId, (update as any).details));
      }
    });
  };

  return (
    <div className="flex flex-col gap-2 py-4">
      <Label className="font-sans text-[10px] font-semibold">Words</Label>

      <div className="flex gap-2">
        <div className="flex flex-1 items-center text-sm text-muted-foreground">
          Lines per Page
        </div>
        <div className="relative w-32">
          <Popover>
            <PopoverTrigger asChild>
              <Button
                className="flex h-8 w-full items-center justify-between text-sm"
                variant="secondary"
              >
                <div className="w-full overflow-hidden text-left">
                  <p className="truncate">
                    {
                      OPTIONS_LINES_PER_PAGE.filter(
                        (option) => option.value === data.linesPerCaption
                      )[0].label
                    }
                  </p>
                </div>
                <ChevronDown className="text-muted-foreground" size={14} />
              </Button>
            </PopoverTrigger>

            <PopoverContent className="z-[300] w-32 p-0">
              {OPTIONS_LINES_PER_PAGE.map((option, index) => (
                <Button
                  size={"sm"}
                  variant="ghost"
                  className="w-full"
                  key={index}
                  onClick={() =>
                    onChange({ type: "linesPerCaption", value: option.value })
                  }
                >
                  {option.label}
                </Button>
              ))}
            </PopoverContent>
          </Popover>
        </div>
      </div>

      <div className="flex gap-2">
        <div className="flex flex-1 items-center text-sm text-muted-foreground">
          Words per line
        </div>
        <div className="flex gap-2">
          <div className="relative w-32">
            <Popover>
              <PopoverTrigger asChild>
                <Button
                  className="flex h-8 w-full items-center justify-between text-sm"
                  variant="secondary"
                >
                  <div className="w-full overflow-hidden text-left">
                    <p className="truncate">
                      {
                        OPTIONS_WORDS_PER_LINE.filter(
                          (option) => option.value === data.wordsPerLine
                        )[0].label
                      }
                    </p>
                  </div>
                  <ChevronDown className="text-muted-foreground" size={14} />
                </Button>
              </PopoverTrigger>

              <PopoverContent className="z-[300] w-32 p-0">
                {OPTIONS_WORDS_PER_LINE.map((option, index) => (
                  <Button
                    size={"sm"}
                    variant="ghost"
                    className="w-full truncate"
                    key={index}
                    onClick={() =>
                      onChange({ type: "wordsPerLine", value: option.value })
                    }
                  >
                    {option.label}
                  </Button>
                ))}
              </PopoverContent>
            </Popover>
          </div>
        </div>
      </div>

      <div className="flex gap-2">
        <div className="flex flex-1 items-center text-sm text-muted-foreground">
          Words in line
        </div>
        <div className="flex gap-2">
          <div className="relative w-32">
            <Popover>
              <PopoverTrigger asChild>
                <Button
                  className="flex h-8 w-full items-center justify-between text-sm"
                  variant="secondary"
                >
                  <div className="w-full overflow-hidden text-left">
                    <p className="truncate">
                      {
                        OPTIONS_WORDS_IN_LINE.filter(
                          (option) => option.value === data.showObject
                        )[0].label
                      }
                    </p>
                  </div>
                  <ChevronDown className="text-muted-foreground" size={14} />
                </Button>
              </PopoverTrigger>

              <PopoverContent className="z-[300] w-32 p-0">
                {OPTIONS_WORDS_IN_LINE.map((option, index) => (
                  <Button
                    size={"sm"}
                    variant="ghost"
                    className="w-full truncate"
                    key={index}
                    onClick={() =>
                      onChange({ type: "showObject", value: option.value })
                    }
                  >
                    {option.label}
                  </Button>
                ))}
              </PopoverContent>
            </Popover>
          </div>
        </div>
      </div>

      <div className="flex gap-2">
        <div className="flex flex-1 items-center text-sm text-muted-foreground">
          Position
        </div>
        <div className="flex gap-2">
          <div className="relative w-32">
            <Popover>
              <PopoverTrigger asChild>
                <Button
                  className="flex h-8 w-full items-center justify-between text-sm"
                  variant="secondary"
                >
                  <div className="w-full overflow-hidden text-left">
                    <p className="truncate">Auto</p>
                  </div>
                  <ChevronDown className="text-muted-foreground" size={14} />
                </Button>
              </PopoverTrigger>

              <PopoverContent className="z-[300] w-32 p-0">
                <Button
                  size={"sm"}
                  variant="ghost"
                  className="w-full"
                  onClick={() => handlePresetPosition("middle")}
                >
                  Auto
                </Button>
                <Button
                  size={"sm"}
                  variant="ghost"
                  className="w-full"
                  onClick={() => handlePresetPosition("up")}
                >
                  Top
                </Button>
                <Button
                  size={"sm"}
                  variant="ghost"
                  className="w-full"
                  onClick={() => handlePresetPosition("middle")}
                >
                  Center
                </Button>
                <Button
                  size={"sm"}
                  variant="ghost"
                  className="w-full"
                  onClick={() => handlePresetPosition("down")}
                >
                  Bottom
                </Button>
              </PopoverContent>
            </Popover>
          </div>
        </div>
      </div>

      <div className="flex gap-2">
        <div className="flex flex-1 items-center text-sm text-muted-foreground">
          Transition
        </div>
        <div className="relative w-32">
          <Popover>
            <PopoverTrigger asChild>
              <Button
                className="flex h-8 w-full items-center justify-between text-sm"
                variant="secondary"
              >
                <div className="w-full overflow-hidden text-left">
                  <p className="truncate">
                    {selectedOptions.length === 0
                      ? "None"
                      : animationOptions.find(
                          (opt) => opt.key === selectedOptions[0]
                        )?.label || "None"}
                  </p>
                </div>
                <ChevronDown className="text-muted-foreground" size={14} />
              </Button>
            </PopoverTrigger>

            <PopoverContent className="w-48 p-2">
              <div className="space-y-1">
                {animationOptions.map((opt) => (
                  <Button
                    key={opt.key}
                    variant={
                      selectedOptions.includes(opt.key) ? "default" : "ghost"
                    }
                    size="sm"
                    className="w-full justify-start text-sm"
                    onClick={() => toggleOption(opt.key)}
                  >
                    {opt.label}
                  </Button>
                ))}
              </div>
            </PopoverContent>
          </Popover>
        </div>
      </div>
    </div>
  );
};

export default CaptionWords;
