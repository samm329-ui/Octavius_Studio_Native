import { Button, buttonVariants } from "@/components/ui/button";
import { HorizontalScroll } from "@/components/ui/horizontal-scroll";
import { ScrollArea } from "@/components/ui/scroll-area";
import { cn } from "@/lib/utils";
import { ChevronRight, Layers, Palette, Plus } from "lucide-react";
import { useState } from "react";
import Draggable from "@/components/shared/draggable";
import { addFileToTimeline } from "@/store/upload-store";
import { nanoid } from "nanoid";
import { useIsDraggingOverTimeline } from "../hooks/is-dragging-over-timeline";

type ActiveAllState = {
  type: string | null;
  all: string | null;
};
interface ControlAllItemsProps {
  type: ActiveAllState;
  handleAllClick: (type: string | null, all: string | null) => void;
}
const TAGS = [
  {
    id: "stickers",
    name: "Stickers"
  },
  {
    id: "shapes",
    name: "Shapes"
  }
];
const STICKERS_TAGS = [
  {
    id: "featured",
    name: "Featured"
  },
  {
    id: "emoji",
    name: "Emoji"
  },
  {
    id: "social",
    name: "Social"
  }
];


export const Elements = () => {
  const [selectedCategoryStickers, setSelectedCategoryStickers] = useState<
    string | null
  >(null);

  const [activeAll, setActiveAll] = useState<ActiveAllState | null>(null);
  const isDraggingOverTimeline = useIsDraggingOverTimeline();

  const handleCategoryStickersClick = async (categoryId: string) => {
    setSelectedCategoryStickers(categoryId);
  };

  const handleAllClick = async (type: string | null, all: string | null) => {
    setActiveAll({ type, all });
  };

  const handleAddAdjustmentLayer = async () => {
    await addFileToTimeline({
      id: nanoid(),
      fileName: "Adjustment Layer",
      filePath: "",
      fileSize: 0,
      contentType: "adjustment/layer",
      type: "adjustment",
      objectUrl: "",
      status: "completed",
      progress: 100,
      createdAt: Date.now(),
      duration: 5000,
    });
  };

  const handleAddColorMatte = async () => {
    await addFileToTimeline({
      id: nanoid(),
      fileName: "Color Matte",
      filePath: "",
      fileSize: 0,
      contentType: "colormatte/layer",
      type: "colormatte",
      objectUrl: "",
      // Default to a visible blue so the matte is not invisible on the
      // canvas. The user can change the color from the Effect Controls
      // panel after the clip is on the timeline.
      color: "#3B82F6",
      status: "completed",
      progress: 100,
      createdAt: Date.now(),
      duration: 5000,
    });
  };
  return (
    <>
      {!activeAll?.type ? (
        <div className="flex flex-1 flex-col max-w-full">
          <div className="text-text-primary flex h-12 flex-none items-center px-4 text-sm font-medium">
            Elements
          </div>

          <ScrollArea className="flex-1 h-[calc(100%-98px)] max-w-full">
            <div className="flex flex-col space-y-4">
              {/* Video Layers Section */}
              <div className="px-4">
                <h3 className="text-xs font-medium text-muted-foreground mb-2">Video Layers</h3>
                <div className="space-y-2">
                  <Draggable
                    data={{
                      id: nanoid(),
                      type: "adjustment",
                      details: { name: "Adjustment Layer" },
                    }}
                  >
                    <div
                      className="flex items-center gap-3 p-3 bg-secondary rounded-sm border hover:border-white/20 transition-colors cursor-pointer"
                      onClick={handleAddAdjustmentLayer}
                    >
                      <div className="w-10 h-10 rounded bg-gray-500/20 flex items-center justify-center">
                        <Layers className="w-5 h-5 text-gray-500" />
                      </div>
                      <div className="flex-1">
                        <div className="text-sm font-medium">Adjustment Layer</div>
                        <div className="text-xs text-muted-foreground">Apply effects to all layers below</div>
                      </div>
                      <Button size="sm" variant="ghost" className="h-7 w-7 p-0">
                        <Plus className="h-4 w-4" />
                      </Button>
                    </div>
                  </Draggable>

                  <Draggable
                    data={{
                      id: nanoid(),
                      type: "colormatte",
                      details: { name: "Color Matte" },
                    }}
                  >
                    <div
                      className="flex items-center gap-3 p-3 bg-secondary rounded-sm border hover:border-white/20 transition-colors cursor-pointer"
                      onClick={handleAddColorMatte}
                    >
                      <div className="w-10 h-10 rounded bg-[#202027] border border-[#34343E] flex items-center justify-center">
                        <Palette className="w-5 h-5 text-[#A78BFA]" />
                      </div>
                      <div className="flex-1">
                        <div className="text-sm font-medium">Color Matte</div>
                        <div className="text-xs text-muted-foreground">Solid color layer</div>
                      </div>
                      <Button size="sm" variant="ghost" className="h-7 w-7 p-0">
                        <Plus className="h-4 w-4" />
                      </Button>
                    </div>
                  </Draggable>
                </div>
              </div>

              <div className="px-4">
                <HorizontalScroll className="w-full" debug={false}>
                  <div className="flex gap-2 pb-2 min-w-max">
                    <Button
                      type="button"
                      className={cn(
                        buttonVariants({
                          variant: "default"
                        }),
                        "h-7 cursor-pointer"
                      )}
                    >
                      All
                    </Button>
                    {TAGS.map((tag) => (
                      <Button
                        type="button"
                        key={tag.id}
                        onClick={() => handleAllClick(tag.id, "all")}
                        variant={"outline"}
                        size={"sm"}
                        className="h-7 cursor-pointer"
                      >
                        {tag.name}
                      </Button>
                    ))}
                  </div>
                </HorizontalScroll>
              </div>

              <div className="flex flex-col">
                <div className="text-text-primary flex h-12 flex-none items-center px-4 text-sm font-medium justify-between">
                  <div>Stickers</div>
                  <div
                    className="text-xs text-muted-foreground flex cursor-pointer"
                    onClick={() => handleAllClick("stickers", "all")}
                  >
                    View all
                    <ChevronRight className="ml-1 h-4 w-4" />
                  </div>
                </div>

                <div className="px-4 flex gap-2">
                  <div className="w-16 h-16 bg-secondary rounded-lg flex items-center justify-center" />
                  <div className="w-16 h-16 bg-secondary rounded-lg flex items-center justify-center" />
                  <div className="w-16 h-16 bg-secondary rounded-lg flex items-center justify-center" />
                  <div className="w-16 h-16 bg-secondary rounded-lg flex items-center justify-center" />
                </div>
              </div>

              {/* section shapes */}
              <div className="flex flex-col">
                <div className="text-text-primary flex h-12 flex-none items-center px-4 text-sm font-medium justify-between">
                  <div>Shapes</div>
                  <div
                    className="text-xs text-muted-foreground flex cursor-pointer"
                    onClick={() => handleAllClick("shapes", "all")}
                  >
                    View all
                    <ChevronRight className="ml-1 h-4 w-4" />
                  </div>
                </div>
                <div className="px-4 flex gap-2">
                  <div className="w-16 h-16 bg-secondary rounded-lg flex items-center justify-center" />
                  <div className="w-16 h-16 bg-secondary rounded-lg flex items-center justify-center" />
                  <div className="w-16 h-16 bg-secondary rounded-lg flex items-center justify-center" />
                  <div className="w-16 h-16 bg-secondary rounded-lg flex items-center justify-center" />
                </div>
              </div>

            </div>
          </ScrollArea>
        </div>
      ) : (
        <>
          <ControlAllItems type={activeAll} handleAllClick={handleAllClick} />
        </>
      )}
    </>
  );
};

const ControlAllItems: React.FC<ControlAllItemsProps> = () => {
  // The only drill-down ever mounted here was the visualizers gallery, whose
  // clip types were unreachable dead ends (no reducer, no native variant �
  // their buttons only logged to the console). Stickers/shapes "View all"
  // already rendered nothing through this path, so the component keeps that
  // same empty contract instead of growing a new one.
  return null;
};
