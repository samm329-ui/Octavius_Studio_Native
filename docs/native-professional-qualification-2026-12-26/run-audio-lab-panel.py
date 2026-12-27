"""Run the mounted Audio Lab Apply control against the native fenced store."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

here=Path(__file__).resolve().parent
root=here.parents[1]
target=Path(os.environ.get('OCTAVIUS_AUDIT_TARGET','D:/octavius-tauri-target'))
deps=target/'debug/deps'
gst=Path(os.environ['LOCALAPPDATA'])/'Programs/gstreamer/1.0/msvc_x86_64'
skia=target/'debug/build/skia-bindings-74aea713c7d56f39/out/skia'
win=Path(os.environ['USERPROFILE'])/'.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/windows_x86_64_msvc-0.52.6/lib'
edge=os.environ.get('OCTAVIUS_AUDIT_EDGE',r'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe')
env={k:v for k,v in os.environ.items() if not k.startswith(('OCTAVIUS_PANEL_','OCTAVIUS_AUDIT_'))}
env.update(OCTAVIUS_PANEL_LAB='1',PATH=str(gst/'bin')+os.pathsep+os.environ['PATH'])
if '--fail' in sys.argv: env['OCTAVIUS_LAB_FAIL']='1'
if '--effects' in sys.argv: env['OCTAVIUS_LAB_EFFECTS']='1'
if '--race' in sys.argv: env['OCTAVIUS_LAB_RACE']='1'
if '--trim-race' in sys.argv: env['OCTAVIUS_LAB_TRIM_RACE']='1'
if '--switch-race' in sys.argv: env['OCTAVIUS_LAB_SWITCH_RACE']='1'
with tempfile.TemporaryDirectory(prefix='octavius-lab-panel-') as tmp:
    work=Path(tmp)
    command=['rustc','--edition=2021','-C','debuginfo=0',
        '-L',f'dependency={deps}','-L',f'native={gst / "lib"}',
        '-L',f'native={win}','-L',f'native={skia}',
        '--extern',f'octavius_core={deps / "liboctavius_core-16ade6cd8771e609.rlib"}',
        '--extern',f'octavius_app={target / "debug/liboctavius_app.rlib"}',
        '--extern',f'octavius_playback={target / "debug/liboctavius_playback.rlib"}',
        '--extern',f'serde_json={deps / "libserde_json-cb129fea70533c24.rlib"}',
        str(here/'audio-lab-panel-native.rs'),'-o',str(work/'native.exe')]
    subprocess.run(command,check=True,env=env,cwd=root,timeout=180)
    subprocess.run(['node',str(here/'build-panel-harness.cjs'),str(work/'bundle.js')],
        check=True,env=env,cwd=root,timeout=60)
    subprocess.run(['node',str(here/'run-panel-harness.cjs'),str(work/'native.exe'),
        str(work/'bundle.js'),str(work),edge],check=True,env=env,cwd=root,timeout=65)
