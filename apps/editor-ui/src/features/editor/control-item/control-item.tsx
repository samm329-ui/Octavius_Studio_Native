/**
 * control-item/control-item.tsx — ENGINE-FIRST
 *
 * Reads active clip from engine selector.
 * No useStore for project state.
 * 
 * NOTE: Text and caption clips are now handled by the Text tab.
 * This component only handles image, video, and audio clips.
 */

import React from "react";
import BasicImage from "./basic-image";
import BasicVideo from "./basic-video";
import BasicAudio from "./basic-audio";
import { MenuItem } from "../menu-item";
import {
  useEngineSelector,
  useEngineDispatch,
} from "../engine/engine-provider";
import { selectActiveClip, selectSelection } from "../engine/selectors";

const ActiveControlItem = ({ trackItem }: { trackItem?: any }) => {
  if (!trackItem) return null;
  
  // Text and caption clips are handled by the Text tab
  if (trackItem.type === "text" || trackItem.type === "caption") {
    return (
      <div className="flex flex-col items-center justify-center h-full text-muted-foreground text-[9px] gap-2 px-4 text-center">
        <p>Use the Text tab to edit text and caption clips</p>
      </div>
    );
  }
  
  return (
    <>
      {
        {
          image:   <BasicImage />,
          video:   <BasicVideo />,
          audio:   <BasicAudio />,
        }[trackItem.type as "image"]
      }
    </>
  );
};

export const ControlItem = () => {
  // Engine is the only source of truth
  const activeClip = useEngineSelector(selectActiveClip);
  const selection = useEngineSelector(selectSelection);
  const allClips = useEngineSelector((p: any) => p.clips || {});

  // For multi-selection: use first selected clip for display
  const displayClip = activeClip ?? (selection.length > 0 ? allClips[selection[0]] ?? null : null);

  if (!displayClip) {
    return <MenuItem />;
  }

  return (
    <div className="w-full flex-none border-l border-border/80 bg-card hidden lg:block" style={{ padding: '4px', fontSize: '10px' }}>
      <ActiveControlItem trackItem={displayClip} />
    </div>
  );
};
