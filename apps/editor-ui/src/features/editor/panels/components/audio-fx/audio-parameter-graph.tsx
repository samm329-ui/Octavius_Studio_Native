/**
 * audio-parameter-graph.tsx — AudioParameterGraph.
 *
 * The graph half of an audio parameter surface. Thin wrapper over the shared
 * native-driven `AudioEffectGraph` (EQ curve, compressor transfer curve,
 * filter slope, saturation curve…) — graphs are never re-derived in JS.
 */

import React from "react";
import { AudioEffectGraph, hasAudioEffectGraph } from "../audio-effect-graph";

export function AudioParameterGraph({
  clipId,
  effectId,
  kind,
  params,
}: {
  clipId: string;
  effectId: string | undefined;
  kind: string;
  params: Record<string, any>;
}) {
  if (!hasAudioEffectGraph(kind)) return null;
  return (
    <div className="rounded border border-[#20222D] bg-[#0B0B0E] overflow-hidden">
      <AudioEffectGraph clipId={clipId} effectId={effectId} kind={kind} params={params} />
    </div>
  );
}

export { hasAudioEffectGraph };
