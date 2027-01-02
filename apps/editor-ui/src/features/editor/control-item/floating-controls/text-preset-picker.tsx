import { ScrollArea } from "@/components/ui/scroll-area";
import { dispatch } from "../../utils/events";
import { EDIT_OBJECT } from "../../store/use-store";
import { CircleOff, XIcon } from "lucide-react";
import useLayoutStore from "../../store/use-layout-store";
import { useRef } from "react";
import useClickOutside from "../../hooks/useClickOutside";
import Draggable from "react-draggable";
import { useEngineDispatch } from "../../engine/engine-provider";
import { dispatchEditorCommand } from "../../bridge/dispatch-facade";

interface IBoxShadow {
  color: string;
  x: number;
  y: number;
  blur: number;
}

interface ITextPreset {
  backgroundColor: string;
  color: string;
  borderRadius: number;
  borderWidth: number;
  borderColor: string;
  boxShadow?: IBoxShadow;
}

export const NONE_PRESET: ITextPreset = {
  backgroundColor: "transparent",
  color: "#ffffff",
  borderRadius: 0,
  borderWidth: 0,
  borderColor: "transparent"
};

export const TEXT_PRESETS: ITextPreset[] = [
  {
    backgroundColor: "#000",
    color: "#fff",
    borderRadius: 20,
    borderWidth: 0,
    borderColor: "transparent"
  },
  {
    backgroundColor: "#fff",
    color: "#000",
    borderRadius: 20,
    borderWidth: 0,
    borderColor: "transparent"
  },
  {
    borderWidth: 12,
    borderColor: "#000",
    borderRadius: 0,
    backgroundColor: "transparent",
    color: "#fff"
  },
  {
    borderWidth: 12,
    borderColor: "#fff",
    borderRadius: 0,
    backgroundColor: "transparent",
    color: "#000"
  },
  {
    backgroundColor: "#8120fd",
    color: "#fff",
    borderRadius: 20,
    borderWidth: 0,
    borderColor: "transparent"
  },
  {
    backgroundColor: "#ffde00",
    color: "#000",
    borderRadius: 20,
    borderWidth: 0,
    borderColor: "transparent"
  },
  {
    backgroundColor: "transparent",
    color: "#6eb5d6",
    borderRadius: 10,
    borderWidth: 12,
    borderColor: "#0f1fac",
    boxShadow: { color: "#0f1fac", x: -12, y: 12, blur: 0 }
  },
  {
    backgroundColor: "transparent",
    color: "#fff",
    borderRadius: 10,
    borderWidth: 12,
    borderColor: "#000",
    boxShadow: { color: "#000", x: -12, y: 12, blur: 0 }
  },
  {
    backgroundColor: "#000",
    color: "#6af1af",
    borderRadius: 20,
    borderWidth: 0,
    borderColor: "transparent"
  },
  {
    backgroundColor: "transparent",
    color: "#fff",
    borderRadius: 10,
    borderWidth: 12,
    borderColor: "#dd4882",
    boxShadow: { color: "#dd4882", x: 0, y: 0, blur: 100 }
  },
  {
    backgroundColor: "transparent",
    color: "#000000",
    borderRadius: 10,
    borderWidth: 0,
    borderColor: "transparent",
    boxShadow: { color: "#5ed869", x: 8, y: 8, blur: 0 }
  },
  {
    backgroundColor: "transparent",
    color: "#f5be36",
    borderRadius: 10,
    borderWidth: 0,
    borderColor: "transparent",
    boxShadow: { color: "#b12019", x: 8, y: 8, blur: 0 }
  },
  {
    backgroundColor: "transparent",
    color: "#eed955",
    borderRadius: 10,
    borderWidth: 12,
    borderColor: "#000000"
  },
  {
    backgroundColor: "transparent",
    color: "#5ba2eb",
    borderRadius: 10,
    borderWidth: 12,
    borderColor: "#ffffff"
  }
];

export const getTextShadow = (boxShadow?: IBoxShadow): string | undefined => {
  if (!boxShadow) return undefined;
  return `${boxShadow.x / 8}px ${boxShadow.y / 8}px ${boxShadow.blur / 8}px ${
    boxShadow.color
  }`;
};
export function buildPresetDetails(preset: any): Record<string, unknown> {
  // Translate the preset into the CANONICAL detail keys that BOTH the text
  // editing panel (BackgroundSection / EffectsSection / ColorsSection) and
  // the export pipeline consume. The old implementation dumped the raw
  // legacy shape (`backgroundColor`, `borderRadius`, `borderWidth`,
  // `boxShadow`) into details:
  //   • no panel control reads those keys, so applying a preset never
  //     updated any slider/toggle/color field in the Text panel;
  //   • the export path interprets them differently from Preview
  //     (`boxShadow` is a BOX shadow natively but a GLYPH text-shadow in
  //     Preview), so preset exports didn't match.
  const src = preset ?? NONE_PRESET;
  const details: Record<string, unknown> = {};

  // Text fill color.
  if (src.color !== undefined) details.color = src.color;

  // Box background → modern box* model.
  const bg = src.backgroundColor ?? "transparent";
  const hasBg = bg !== "transparent";
  details.boxBackgroundEnabled = hasBg;
  details.boxColor = hasBg ? bg : "transparent";
  details.boxOpacity = 1;
  details.boxStyle = "solid";
  const radius = typeof src.borderRadius === "number" ? src.borderRadius : 0;
  details.boxRadius = radius;
  details.boxRadiusLinked = true;
  details.boxRadiusTL = radius;
  details.boxRadiusTR = radius;
  details.boxRadiusBL = radius;
  details.boxRadiusBR = radius;

  // Glyph stroke + shadow → modern `effects` layers. The legacy preview
  // scaled boxShadow by /8 for its CSS text-shadow — keep that scaling so
  // the visual result is unchanged, now carried in effects.shadow which
  // renders identically in Preview and export.
  const bw = typeof src.borderWidth === "number" ? src.borderWidth : 0;
  const bs = src.boxShadow as IBoxShadow | undefined;
  const hasShadow =
    !!bs &&
    bs.color !== "transparent" &&
    (bs.x !== 0 || bs.y !== 0 || (bs.blur ?? 0) > 0);
  details.effects = {
    stroke:
      bw > 0
        ? { enabled: true, layers: [{ color: src.borderColor ?? "#000000", width: bw, opacity: 1 }] }
        : { enabled: false, layers: [] },
    shadow: hasShadow
      ? {
          enabled: true,
          layers: [
            {
              x: bs.x / 8,
              y: bs.y / 8,
              blur: (bs.blur ?? 0) / 8,
              color: bs.color,
              opacity: 1,
            },
          ],
        }
      : { enabled: false, layers: [] },
    glow: { enabled: false, layers: [] },
  };

  // Neutralize the legacy carriers so no double-application survives an
  // older clip's state (raw backgroundColor container fill, borderWidth
  // glyph stroke, boxShadow box-shadow).
  details.backgroundColor = "transparent";
  details.borderWidth = 0;
  details.borderColor = "transparent";
  details.boxShadow = undefined;

  // Stale box-model keys from a previously applied preset must not survive:
  // a leftover border/backdrop made the applied result diverge from the
  // thumbnail (e.g. sharp vs curved, ghost borders).
  details.boxBorderWidth = 0;
  details.boxBorderColor = "transparent";
  details.boxShadow2 = undefined;
  details.boxBlur = 0;
  details.backdropBlur = 0;

  // Every thumbnail renders bold — carry that into the clip so the applied
  // result matches what the picker shows.
  if (src !== NONE_PRESET) {
    details.fontWeight = "bold";
  }

  // Presets define the whole look: clear per-word overrides so leftover
  // wordBackgrounds / per-word effects can't fight the new preset.
  details.wordBackgrounds = {};
  // `wordBoxes` is NOT an orphan: the Rust builder, clip evaluator and
  // text render IR all read it as the per-word box carrier. Leaving it
  // untouched kept a white per-word rectangle alive after a no-background
  // preset even though `boxBackgroundEnabled` was false.
  details.wordBoxes = {};
  details.wordShadows = {};
  details.wordGlows = {};
  details.wordStrokes = {};
  details.wordOutlines = {};
  return details;
}

export const applyPreset = (preset: any, trackItem: any) => {
  const index = preset === NONE_PRESET ? 0 : TEXT_PRESETS.indexOf(preset) + 1;
  if (index < 1 && preset !== NONE_PRESET) return;
  void dispatchEditorCommand({
    type: "EDIT_TEXT",
    payload: { clipId: trackItem.id, edit: { kind: "textPreset", presetIndex: index } },
  });
};
export default function TextPresetPicker({
  trackItem
}: {
  trackItem: any;
}) {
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
        <p className="text-sm font-bold">Presets</p>
        <div className="h-4 w-4" onClick={() => setFloatingControl("")}>
          <XIcon className="h-3 w-3 cursor-pointer font-extrabold text-muted-foreground" />
        </div>
      </div>

      <ScrollArea className="h-[400px] w-full py-0">
        <div className="grid grid-cols-3 gap-2 px-4">
          <div
            onClick={() => applyPreset(NONE_PRESET, trackItem)}
            className="flex h-[70px] cursor-pointer items-center justify-center bg-zinc-800"
          >
            <CircleOff />
          </div>

          {TEXT_PRESETS.map((preset, index) => (
            <div
              key={index}
              onClick={() => applyPreset(preset, trackItem)}
              className="text-md flex h-[70px] cursor-pointer items-center justify-center bg-zinc-800"
            >
              <div
                style={{
                  backgroundColor: preset.backgroundColor,
                  color: preset.color,
                  borderRadius: `${preset.borderRadius}px`,
                  WebkitTextStroke: `2px ${preset.borderColor}`,
                  paintOrder: "stroke fill",
                  fontWeight: "bold",
                  textShadow: getTextShadow(preset.boxShadow)
                }}
                className="h-6 place-content-center px-2"
              >
                Text
              </div>
            </div>
          ))}
        </div>
      </ScrollArea>
    </div>
  );
}
