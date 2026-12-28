// Part 1 of the split module (mechanical; logic unchanged).
import { Alignment, FontCase, TextDecoration } from "./part_02";
import { Button } from "@/components/ui/button";
import {
  Popover,
  PopoverContent,
  PopoverTrigger
} from "@/components/ui/popover";
import { ScrollArea } from "@/components/ui/scroll-area";
import useDataState from "../../../store/use-data-state";
import { ChevronDown, Search, Strikethrough, Underline, X } from "@/components/shared/premium-lucide";
import { useEffect, useState } from "react";
import Opacity from "../opacity";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import ColorPicker from "@/components/color-picker";
import { ICompactFont, IFont } from "../../../interfaces/editor";
import useLayoutStore from "../../../store/use-layout-store";
import { useIsLargeScreen } from "@/hooks/use-media-query";
import { beginEffectDrag, endEffectDrag, tickEffectDrag } from "../../../player/effect-drag";
import { onChangeFontFamily } from "../../floating-controls/font-family-picker";


export interface TextControlsProps {
  trackItem: any;
  properties: any;
  selectedFont: ICompactFont;
  onChangeFontFamily: (font: ICompactFont) => void;
  handleChangeFontStyle: (font: IFont) => void;
  onChangeFontSize: (v: number) => void;
  handleColorChange: (color: string) => void;
  handleBackgroundChange: (color: string) => void;
  onChangeTextAlign: (v: string) => void;
  onChangeTextDecoration: (v: string) => void;
  handleChangeOpacity: (v: number) => void;
}

export const TextControls = ({
  trackItem,
  properties,
  selectedFont,
  onChangeFontFamily,
  handleChangeFontStyle,
  onChangeFontSize,
  handleColorChange,
  handleBackgroundChange,
  onChangeTextAlign,
  onChangeTextDecoration,
  handleChangeOpacity
}: TextControlsProps) => {
  return (
    <div className="flex flex-col gap-2 py-4">
      <Label className="font-sans text-[10px] font-semibold">Styles</Label>
      <FontFamily
        handleChangeFont={onChangeFontFamily}
        fontFamilyDisplay={properties.fontFamilyDisplay}
      />

      <FontStyle
        selectedFont={selectedFont}
        handleChangeFontStyle={handleChangeFontStyle}
      />
      <FontSize value={properties.fontSize} onChange={onChangeFontSize} />
      <FontColor
        value={properties.color}
        handleColorChange={handleColorChange}
      />
      <FontBackground
        value={properties.backgroundColor}
        handleColorChange={handleBackgroundChange}
      />
      <Alignment value={properties.textAlign} onChange={onChangeTextAlign} />
      <TextDecoration
        value={properties.textDecoration}
        onChange={onChangeTextDecoration}
      />
      <FontCase id={trackItem.id} />

      <Opacity
        onChange={(v: number) => handleChangeOpacity(v)}
        value={properties.opacity ?? 100}
      />
    </div>
  );
};

export const FontBackground = ({
  value,
  handleColorChange
}: {
  value: string;
  handleColorChange: (color: string) => void;
}) => {
  const [localValue, setLocalValue] = useState<string>(value);
  const [open, setOpen] = useState(false);
  const isLargeScreen = useIsLargeScreen();
  const { setControItemDrawerOpen, setTypeControlItem, setLabelControlItem } =
    useLayoutStore();

  useEffect(() => {
    setLocalValue(value);
  }, [value]);

  const handleColorClick = () => {
    if (!isLargeScreen) {
      setControItemDrawerOpen(true);
      setTypeControlItem("backgroundColor");
      setLabelControlItem("Background Color");
    }
  };

  return (
    <div className="flex gap-2">
      <div className="flex flex-1 items-center text-sm text-muted-foreground">
        Fill
      </div>
      {isLargeScreen ? (
        <div className="relative w-32">
          <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
              <div className="relative">
                <div
                  style={{ background: localValue || "#ffffff" }}
                  className="absolute left-0.5 top-0.5 h-7 w-7 flex-none cursor-pointer rounded-md border border-border"
                />

                <Input
                  className="pointer-events-none h-8 pl-10"
                  value={localValue}
                  onChange={() => {}}
                />
              </div>
            </PopoverTrigger>

            <PopoverContent
              side="bottom"
              align="end"
              className="z-[300] w-[280px] p-4"
            >
              <div className="drag-handle flex w-[266px] cursor-grab justify-between rounded-t-lg bg-popover px-4 pt-4">
                <p className="text-sm font-bold">Fill</p>
                <div
                  className="h-4 w-4"
                  onClick={() => {
                    setOpen(false);
                  }}
                >
                  <X className="h-4 w-4 cursor-pointer font-extrabold text-muted-foreground" />
                </div>
              </div>
              <ColorPicker
                value={localValue}
                format="hex"
                solid={true}
                onChange={(v: string) => {
                  setLocalValue(v);
                  handleColorChange(v);
                }}
              />
            </PopoverContent>
          </Popover>
        </div>
      ) : (
        <div className="relative w-32">
          <div className="relative cursor-pointer" onClick={handleColorClick}>
            <div
              style={{ background: localValue || "#ffffff" }}
              className="absolute left-0.5 top-0.5 h-7 w-7 flex-none rounded-md border border-border"
            />

            <Input
              className="pointer-events-none h-8 pl-10"
              value={localValue}
              onChange={() => {}}
            />
          </div>
        </div>
      )}
    </div>
  );
};
export const FontColor = ({
  value,
  handleColorChange
}: {
  value: string;
  handleColorChange: (color: string) => void;
}) => {
  const [localValue, setLocalValue] = useState<string>(value);
  const [open, setOpen] = useState(false);
  const isLargeScreen = useIsLargeScreen();
  const { setControItemDrawerOpen, setTypeControlItem, setLabelControlItem } =
    useLayoutStore();

  useEffect(() => {
    setLocalValue(value);
  }, [value]);

  const handleColorClick = () => {
    if (!isLargeScreen) {
      setControItemDrawerOpen(true);
      setTypeControlItem("color");
      setLabelControlItem("Color");
    }
  };

  return (
    <div className="flex gap-2">
      <div className="flex flex-1 items-center text-sm text-muted-foreground">
        Color
      </div>
      {isLargeScreen ? (
        <div className="relative w-32">
          <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
              <div className="relative">
                <div
                  style={{ background: localValue || "#ffffff" }}
                  className="absolute left-0.5 top-0.5 h-7 w-7 flex-none cursor-pointer rounded-md border border-border"
                />

                <Input
                  className="pointer-events-none h-8 pl-10"
                  value={localValue}
                  onChange={() => {}}
                />
              </div>
            </PopoverTrigger>
            <PopoverContent
              side="bottom"
              align="end"
              className="z-[300] w-[280px] p-4"
            >
              <div className="drag-handle flex w-[266px] cursor-grab justify-between rounded-t-lg bg-popover px-4 pt-4">
                <p className="text-sm font-bold">Color</p>
                <div
                  className="h-4 w-4"
                  onClick={() => {
                    setOpen(false);
                  }}
                >
                  <X className="h-4 w-4 cursor-pointer font-extrabold text-muted-foreground" />
                </div>
              </div>
              <ColorPicker
                value={localValue}
                format="hex"
                solid={true}
                onChange={(v: string) => {
                  setLocalValue(v);
                  handleColorChange(v);
                }}
              />
            </PopoverContent>
          </Popover>
        </div>
      ) : (
        <div className="relative w-32">
          <div className="relative cursor-pointer" onClick={handleColorClick}>
            <div
              style={{ background: localValue || "#ffffff" }}
              className="absolute left-0.5 top-0.5 h-7 w-7 flex-none rounded-md border border-border"
            />

            <Input
              className="pointer-events-none h-8 pl-10"
              value={localValue}
              onChange={() => {}}
            />
          </div>
        </div>
      )}
    </div>
  );
};

export const FontSize = ({
  value,
  onChange
}: {
  value: number;
  onChange: (v: number) => void;
}) => {
  const [localValue, setLocalValue] = useState<string | number>(value);

  useEffect(() => {
    setLocalValue(value);
  }, [value]);

  useEffect(() => {
    return () => {
      endEffectDrag("font size unmounted");
    };
  }, []);

  const commit = (raw: string | number) => {
    if (raw === "") return;
    const parsed = Number(raw);
    if (Number.isFinite(parsed) && parsed > 0) {
      onChange(parsed);
      tickEffectDrag();
    }
  };

  const handleBlur = () => {
    commit(localValue);
    endEffectDrag("font size");
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter") {
      commit(localValue);
      endEffectDrag("font size");
    }
  };

  return (
    <div className="flex gap-2">
      <div className="flex flex-1 items-center text-sm text-muted-foreground">
        Size
      </div>
      <div className="relative w-32">
        <Input
          className="h-8"
          value={localValue}
          onFocus={() => beginEffectDrag()}
          onChange={(e) => {
            const newValue = e.target.value;

            // Allow empty string while editing; propagate positive numbers live
            if (
              newValue === "" ||
              (!Number.isNaN(Number(newValue)) && Number(newValue) >= 0)
            ) {
              setLocalValue(newValue);
              commit(newValue);
            }
          }}
          onBlur={handleBlur}
          onKeyDown={handleKeyDown}
        />
      </div>
    </div>
  );
};

export const FontFamily = ({
  handleChangeFont,
  fontFamilyDisplay
}: {
  handleChangeFont: (font: ICompactFont) => void;
  fontFamilyDisplay: string;
}) => {
  const isLargeScreen = useIsLargeScreen();
  const { setFloatingControl, trackItem } = useLayoutStore();
  const { compactFonts } = useDataState();
  const [value, setValue] = useState("");
  const [fonts, setFonts] = useState<ICompactFont[]>(compactFonts);
  useEffect(() => {
    const filteredFonts = compactFonts.filter((font) =>
      font.family.toLowerCase().includes(value.toLowerCase())
    );
    setFonts(filteredFonts);
  }, [value]);

  return (
    <div className="flex gap-2">
      <div className="flex flex-1 items-center text-sm text-muted-foreground">
        Font
      </div>
      {isLargeScreen ? (
        <div className="relative w-32">
          <Button
            className="flex h-8 w-32 items-center justify-between text-sm"
            variant="secondary"
            onClick={() => setFloatingControl("font-family-picker")}
          >
            <div className="w-full overflow-hidden text-left">
              <p className="truncate">{fontFamilyDisplay}</p>
            </div>
            <ChevronDown className="text-muted-foreground" size={14} />
          </Button>
        </div>
      ) : (
        <div>
          <Popover>
            <PopoverTrigger asChild>
              <Button
                className="flex h-8 items-center justify-between text-sm w-32"
                variant="secondary"
              >
                <div className="w-full overflow-hidden text-left">
                  <p className="truncate"> {fontFamilyDisplay}</p>
                </div>
                <ChevronDown className="text-muted-foreground" size={14} />
              </Button>
            </PopoverTrigger>

            <PopoverContent className="z-[300] w-full p-0 -ml-4">
              <div className="relative flex items-center rounded-md border focus-within:ring-1 focus-within:ring-ring pl-2">
                <Search className="h-5 w-5 text-muted-foreground" />
                <Input
                  type="email"
                  placeholder="Search font..."
                  className="border-0 focus-visible:ring-0 shadow-none !bg-transparent"
                  value={value}
                  onChange={(e) => setValue(e.target.value)}
                />
              </div>
              <ScrollArea className="h-[300px] w-full py-2">
                {fonts.length > 0 ? (
                  fonts.map((font, index) => (
                    <div
                      key={index}
                      onClick={() => {
                        if (trackItem) {
                          onChangeFontFamily(font, trackItem);
                        }
                      }}
                      className="cursor-pointer px-2 py-1 hover:bg-zinc-800/50"
                    >
                      {font.default.preview ? (
                        <img
                          style={{ filter: "invert(100%)" }}
                          src={font.default.preview}
                          alt={font.family}
                        />
                      ) : (
                        <span className="text-xs text-white">{font.family}</span>
                      )}
                    </div>
                  ))
                ) : (
                  <p className="py-2 text-center text-sm text-muted-foreground">
                    No font found
                  </p>
                )}
              </ScrollArea>
            </PopoverContent>
          </Popover>
        </div>
      )}
    </div>
  );
};
export const FontStyle = ({
  selectedFont,
  handleChangeFontStyle
}: {
  selectedFont: ICompactFont;
  handleChangeFontStyle: (font: IFont) => void;
}) => {
  return (
    <div className="flex gap-2">
      <div className="flex flex-1 items-center text-sm text-muted-foreground">
        Weight
      </div>
      <div className="relative w-32">
        <Popover>
          <PopoverTrigger asChild>
            <Button
              className="flex h-8 w-full items-center justify-between text-sm"
              variant="secondary"
            >
              <div className="w-full overflow-hidden text-left">
                <p className="truncate"> {selectedFont.name}</p>
              </div>
              <ChevronDown className="text-muted-foreground" size={14} />
            </Button>
          </PopoverTrigger>

          <PopoverContent className="z-[300] w-28 p-0">
            {selectedFont.styles.map((style, index) => {
              const fontFamilyEnd = style.postScriptName.lastIndexOf("-");
              const styleName = style.postScriptName
                .substring(fontFamilyEnd + 1)
                .replace("Italic", " Italic");
              return (
                <div
                  className="flex h-6 cursor-pointer items-center px-2 py-3.5 text-sm text-zinc-300 hover:bg-zinc-800 hover:text-zinc-100"
                  key={index}
                  onClick={() => handleChangeFontStyle(style)}
                >
                  {styleName}
                </div>
              );
            })}
          </PopoverContent>
        </Popover>
      </div>
    </div>
  );
};
