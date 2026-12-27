import React from 'react';
import { createRoot } from 'react-dom/client';
import { TransitionEditView } from '../../apps/editor-ui/src/features/editor/panels/transition-panel';
import { initialize, useAuditState } from './panel-harness-provider';

function Harness() {
  const state = useAuditState();
  if (!state) return null;
  return <><TransitionEditView transition={state.project.transitions.tr1} />
    <pre id="evidence">{JSON.stringify({applied:state.applied, reopenedDurationMs:state.reopenedDurationMs,
      durationMs:state.project.transitions.tr1.durationMs, alignment:state.project.transitions.tr1.alignment,
      reopenedAlignment:state.reopenedAlignment, easing:state.project.transitions.tr1.easing,
      reopenedEasing:state.reopenedEasing, reverse:state.project.transitions.tr1.reverse,
      reopenedReverse:state.reopenedReverse, evaluatedClips:state.evaluatedClips,
      evaluatedAt2250Ms:state.evaluatedAt2250Ms, localDurationMs:state.localDurationMs,
      receipt:state.rpc?.receipt, fence:state.rpc?.fence})}</pre></>;
}
initialize().then(() => createRoot(document.getElementById('root')!).render(<Harness />));
