"""Probe additional chroma, range and depth combinations through the native provider."""
import argparse
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile

p = argparse.ArgumentParser()
for name in ('probe', 'ffmpeg', 'ffprobe'):
    p.add_argument(name, type=Path)
a = p.parse_args()
probe, ffmpeg, ffprobe = (str(x.resolve()) for x in (a.probe, a.ffmpeg, a.ffprobe))
env = dict(os.environ, PATH=str(Path(ffmpeg).parent) + os.pathsep + os.environ['PATH'])
with tempfile.TemporaryDirectory(prefix='octavius-sampling-') as tmp:
    root = Path(tmp)
    w, h = 1024, 32
    for depth in (10, 12, 16):
        scale = 1 << (depth - 8)
        y = b''.join(struct.pack('<H', round((16 + 219*x/(w-1))*scale))
                     for _ in range(h) for x in range(w))
        uv = struct.pack('<H', 128*scale) * (w*h)
        (root / f'{depth}.yuv').write_bytes((y + uv + uv)*3)
    cases = [
        ('avc420-10', 10, 'yuv420p10le', ['-c:v','libx264','-qp','0']),
        ('hevc420-10', 10, 'yuv420p10le', ['-c:v','libx265','-x265-params','pools=1:frame-threads=1:log-level=error:lossless=1']),
        ('hevc420-12', 12, 'yuv420p12le', ['-c:v','libx265','-x265-params','pools=1:frame-threads=1:log-level=error:lossless=1']),
        ('prores422-10', 10, 'yuv422p10le', ['-c:v','prores_ks','-profile:v','3']),
        ('ffv1-444-16', 16, 'yuv444p16le', ['-c:v','ffv1']),
    ]
    for name, depth, fmt, opts in cases:
        out = root / (name + ('.mov' if name.startswith('prores') else '.mkv'))
        cmd = [ffmpeg,'-v','error','-y','-f','rawvideo','-pixel_format',f'yuv444p{depth}le',
               '-video_size',f'{w}x{h}','-framerate','30','-i',str(root / f'{depth}.yuv'),
               '-threads','2',*opts,'-pix_fmt',fmt,'-color_range','tv','-colorspace','bt709',
               '-color_trc','bt709','-color_primaries','bt709',str(out)]
        try:
            subprocess.run(cmd,check=True,capture_output=True,timeout=60,env=env)
            meta = subprocess.run([ffprobe,'-v','error','-show_entries',
                'stream=codec_name,profile,pix_fmt,color_range,color_space','-of','json',str(out)],
                check=True,capture_output=True,text=True,timeout=15,env=env)
            print(name, json.dumps(json.loads(meta.stdout)['streams'][0]), flush=True)
            result = subprocess.run([probe,str(out)],capture_output=True,text=True,timeout=60,env=env)
            print(result.stdout, 'exit=',result.returncode, result.stderr[-1000:], flush=True)
        except subprocess.SubprocessError as e:
            print(name, 'UNVERIFIED', str(e), getattr(e,'stderr',b'')[-1000:], flush=True)
