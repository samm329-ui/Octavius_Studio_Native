import React, { useState } from 'react';
import { createRoot } from 'react-dom/client';
import { VideoPanel } from '../../apps/editor-ui/src/features/editor/export-workspace/video-panel';
import { RenderingSection } from '../../apps/editor-ui/src/features/editor/export-workspace/rendering-section';
import { AudioPanel } from '../../apps/editor-ui/src/features/editor/export-workspace/audio-panel';
import { ColorPanel } from '../../apps/editor-ui/src/features/editor/export-workspace/color-panel';
import { startArgsFromConfig } from '../../apps/editor-ui/src/features/editor/export-workspace/export-client';
import { defaultConfig, type ExportConfiguration } from '../../apps/editor-ui/src/features/editor/render/export/export-config';

function Harness() {
  const [config,setConfig] = useState(() => defaultConfig({width:1920,height:1080,fps:24}));
  const controller = {
    config, capabilities:null, source:{fps:24},
    update:(patch: Partial<ExportConfiguration> | ((c:ExportConfiguration)=>ExportConfiguration)) =>
      setConfig(current=>typeof patch==='function' ? patch(current) : {...current,...patch}),
  } as any;
  const wire = startArgsFromConfig(config, {width:1920,height:1080,fps:24,durationMs:1000}, null);
  return <><VideoPanel controller={controller}/><RenderingSection controller={controller}/>
    <AudioPanel controller={controller}/><ColorPanel controller={controller}/>
    <pre id="export-evidence">{JSON.stringify(config)}</pre>
    <pre id="export-wire">{JSON.stringify(wire)}</pre></>;
}
createRoot(document.getElementById('root')!).render(<Harness/>);
