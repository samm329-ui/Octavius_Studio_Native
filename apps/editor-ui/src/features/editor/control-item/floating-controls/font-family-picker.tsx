import { useRef, useState } from "react";
import useDataState from "../../store/use-data-state";
import { SearchIcon, X } from "lucide-react";
import { ScrollArea } from "@/components/ui/scroll-area";
import Draggable from "react-draggable";
import useLayoutStore from "../../store/use-layout-store";
import useClickOutside from "../../hooks/useClickOutside";
import { ICompactFont } from "../../interfaces/editor";
import { ensureCatalogFace, loadFonts } from "../../utils/fonts";
import { dispatch } from "../../utils/events";
import { useEngineDispatch } from "../../engine/engine-provider";
import { updateDetails, updateTransform } from "../../engine/commands";
import { dispatchEditorCommand } from "../../bridge/dispatch-facade";
import { EDIT_OBJECT } from "../../store/use-store";

export const onChangeFontFamily = async (
  font: ICompactFont,
  trackItem: any
) => {
  const fontName = font.default.family;
  const fontUrl = font.default.url;

  if (fontUrl) {
    await loadFonts([
      {
        family: fontName,
        url: fontUrl
      }
    ]);
  }
  // Family selection must not silently replace a requested bold/italic face
  // with the base file. Register the concrete face for the clip's current
  // weight/style when the catalog has one.
  await ensureCatalogFace(
    fontName,
    trackItem?.details?.fontWeight ?? "400",
    trackItem?.details?.fontStyle ?? "normal"
  );

  if (!trackItem?.id) return;
  void dispatchEditorCommand(updateDetails(trackItem.id, {
          fontFamily: fontName,
          fontUrl: fontUrl
        }));
};
export default function FontFamilyPicker() {
  const { compactFonts } = useDataState();
  const [search, setSearch] = useState("");
  const { setFloatingControl, trackItem } = useLayoutStore();

  const filteredFonts = compactFonts.filter((font) =>
    font.family.toLowerCase().includes(search.toLowerCase())
  );

  const floatingRef = useRef<HTMLDivElement>(null);
  useClickOutside(floatingRef as React.RefObject<HTMLElement>, () =>
    setFloatingControl("")
  );

  return (
    <div
      ref={floatingRef}
      className="absolute left-full top-2 z-200 ml-2 w-64 bg-card p-0 border"
    >
      <div className="handle flex cursor-grab justify-between px-2 py-4">
        <p className="text-sm font-bold">Fonts</p>
        <div className="h-4 w-4" onClick={() => setFloatingControl("")}>
          <X className="h-4 w-4 cursor-pointer font-extrabold text-muted-foreground" />
        </div>
      </div>
      <div className="flex items-center p-2">
        <SearchIcon className="mr-2 h-4 w-4 shrink-0 opacity-50" />
        <input
          type="text"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          placeholder="Search font..."
          className="w-full rounded-md bg-transparent p-1 text-sm text-muted-foreground outline-none"
        />
      </div>
      <ScrollArea className="h-[400px] w-full py-2">
        {filteredFonts.length > 0 ? (
          filteredFonts.map((font, index) => (
            <div
              key={index}
              onClick={() => {
                if (trackItem) {
                  onChangeFontFamily(font, trackItem);
                }
              }}
              className="cursor-pointer px-2 py-1 hover:bg-zinc-800/50"
            >
              <div className="flex items-center gap-2">
                {font.default.preview ? (
                  <img
                    className="w-10 h-8 rounded object-contain flex-none"
                    style={{ filter: "invert(100%)" }}
                    src={font.default.preview}
                    alt={font.family}
                  />
                ) : (
                  <span
                    aria-hidden="true"
                    className="w-10 h-8 rounded flex-none flex items-center justify-center bg-white/5 text-[13px] text-white"
                  >
                    Aa
                  </span>
                )}
                <div className="flex flex-col min-w-0 flex-1">
                  <span className="text-[11px] text-white truncate">
                    {font.family}
                  </span>
                  <span className="text-[10px] text-zinc-400 truncate">
                    AaBbCcDd
                  </span>
                </div>
              </div>
            </div>
          ))
        ) : (
          <p className="py-2 text-center text-sm text-muted-foreground">
            No font found
          </p>
        )}
      </ScrollArea>
    </div>
  );
}
