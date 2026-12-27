const fs = require('node:fs'), path = require('node:path');
const ui = path.resolve('apps/editor-ui');
const esbuild = require(path.join(ui,'node_modules/.pnpm/esbuild@0.28.1/node_modules/esbuild'));
const provider = path.join(__dirname,process.env.OCTAVIUS_PANEL_FACADE ? 'panel-harness-facade-provider.tsx' : 'panel-harness-provider.tsx');
esbuild.build({
  entryPoints:[path.join(__dirname,process.env.OCTAVIUS_PANEL_TIMELINE ? 'timeline-panel-harness.tsx' : process.env.OCTAVIUS_PANEL_TRACKS ? 'tracks-panel-harness.tsx' : process.env.OCTAVIUS_PANEL_LAB ? 'audio-lab-panel-harness.tsx' : process.env.OCTAVIUS_PANEL_RELINK ? 'relink-panel-harness.tsx' : process.env.OCTAVIUS_PANEL_SOURCE ? 'source-panel-harness.tsx' : process.env.OCTAVIUS_PANEL_PROJECT ? 'project-panel-harness.tsx' : process.env.OCTAVIUS_PANEL_TOOLBAR ? 'toolbar-panel-harness.tsx' : process.env.OCTAVIUS_PANEL_EFFECTS ? 'effects-panel-harness.tsx' : process.env.OCTAVIUS_PANEL_KEYFRAMES ? 'keyframe-panel-harness.tsx' : process.env.OCTAVIUS_PANEL_EXPORT ? 'export-panel-harness.tsx' : 'panel-harness-entry.tsx')], bundle:true, platform:'browser',
  outfile:process.argv[2], tsconfig:path.join(ui,'tsconfig.json'), nodePaths:[path.join(ui,'node_modules')],
  define:{'process.env.NODE_ENV':'"production"'}, logLevel:'warning',
  plugins:[{name:'panel-audit',setup(build) {
    if(!process.env.OCTAVIUS_PANEL_TIMELINE && !process.env.OCTAVIUS_PANEL_LAB && !process.env.OCTAVIUS_PANEL_KEYFRAMES && !process.env.OCTAVIUS_PANEL_TOOLBAR && !process.env.OCTAVIUS_PANEL_EFFECTS && !process.env.OCTAVIUS_PANEL_PROJECT) build.onResolve({filter:/engine\/engine-provider$|\.\.\/engine\/engine-provider$/}, () => ({path:provider}));
    build.onResolve({filter:/^\.\/panel-harness-provider$/}, () => ({path:provider}));
    build.onLoad({filter:/[\\/]panels[\\/]transition-panel\.tsx$/}, async args => ({
      contents:await fs.promises.readFile(args.path,'utf8')+'\nexport { TransitionEditView };\n',
      loader:'tsx', resolveDir:path.dirname(args.path)
    }));
  }}]
}).catch(() => process.exit(1));
