import React from "react";
import AudioGraphPanel from "./audio-graph-panel";
import { SessionHealthNotice } from "./session-health-notice";

const AudioGraphMount: React.FC = () => {
  return (
    <>
      <AudioGraphPanel />
      <SessionHealthNotice />
    </>
  );
};

export { AudioGraphMount };
export default AudioGraphMount;
