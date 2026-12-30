"""Build the isolated native probe and compare its decoded source slice."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import wave

import numpy as np

here=Path(__file__).resolve().parent
target=Path(sys.argv[1] if len(sys.argv)>1 else 'D:/octavius-tauri-target')
deps=target/'debug/deps'
gst=Path(os.environ['LOCALAPPDATA'])/'Programs/gstreamer/1.0/msvc_x86_64'
skia=target/'debug/build/skia-bindings-74aea713c7d56f39/out/skia'
win=Path(os.environ['USERPROFILE'])/'.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/windows_x86_64_msvc-0.52.6/lib'
with tempfile.TemporaryDirectory(prefix='octavius-lab-audit-') as tmp:
    work=Path(tmp)
    command=['rustc','--edition=2021','-C','debuginfo=0',
        '-L',f'dependency={deps}','-L',f'native={gst / "lib"}',
        '-L',f'native={win}','-L',f'native={skia}',
        '--extern',f'octavius_core={deps / "liboctavius_core-16ade6cd8771e609.rlib"}',
        '--extern',f'octavius_app={target / "debug/liboctavius_app.rlib"}',
        '--extern',f'octavius_playback={target / "debug/liboctavius_playback.rlib"}',
        '--extern',f'ner_audio={deps / "libner_audio-446aa966423bf29f.rlib"}',
        '--extern',f'octavius_audio_lab_core={deps / "liboctavius_audio_lab_core-505ace9047e93813.rlib"}',
        '--extern',f'serde_lab={deps / "libserde_json-ef830afa933dc0ba.rlib"}',
        '--extern',f'serde_json={deps / "libserde_json-cb129fea70533c24.rlib"}',
        str(here/'verify-audio-lab-repoint.rs'),'-o',str(work/'probe.exe')]
    subprocess.run(command,check=True,timeout=180)
    mix_command=['rustc','--edition=2021','-C','debuginfo=0','-L',f'dependency={deps}',
        '-L',f'native={gst / "lib"}','--extern',f'ner_audio={target / "debug/libner_audio.rlib"}',
        '--extern',f'ner_protocol={deps / "libner_protocol-de5ad0e6671d6741.rlib"}',
        '--extern',f'serde_json={deps / "libserde_json-cb129fea70533c24.rlib"}',
        str(here/'verify-audio-lab-mix.rs'),'-o',str(work/'mix.exe')]
    subprocess.run(mix_command,check=True,timeout=180)
    rng=np.random.default_rng(907)
    pcm=rng.integers(-12000,12000,size=(48000*4,2),dtype=np.int16)
    source=work/'source.wav'
    with wave.open(str(source),'wb') as wav:
        wav.setparams((2,2,48000,0,'NONE','not compressed'))
        wav.writeframes(pcm.astype('<i2').tobytes())
    env=dict(os.environ,PATH=str(gst/'bin')+os.pathsep+os.environ['PATH'])
    subprocess.run([str(work/'probe.exe'),str(work/'project.octavius'),str(source)],
                   env=env,check=True,timeout=90)
    decoded=np.fromfile(work/'project.f32',dtype='<f4').reshape(-1,2)
    reference=pcm[48000:144000].astype(np.float64)/32768
    error=float(np.max(np.abs(decoded-reference)))
    print('native_bake_slice_frames',len(decoded),'max_sample_error',error)
    assert error<=1/32768, error
    baked=work/'baked.wav'
    with wave.open(str(baked),'wb') as wav:
        wav.setparams((2,2,48000,0,'NONE','not compressed'))
        wav.writeframes(pcm[48000:144000].astype('<i2').tobytes())
    subprocess.run([str(work/'mix.exe'),str(source),str(baked)],env=env,check=True,timeout=90)
