"""Exercise the native still provider across generated TIFF, DPX and EXR files."""
import argparse
import os
from pathlib import Path
import runpy
import subprocess
import tempfile

parser = argparse.ArgumentParser()
parser.add_argument('ffmpeg', type=Path)
parser.add_argument('ffprobe', type=Path)
parser.add_argument('probe', type=Path)
parser.add_argument('--only', help='Run the named fixture only')
args = parser.parse_args()
ffmpeg, ffprobe, probe = (p.resolve() for p in (args.ffmpeg, args.ffprobe, args.probe))
png = runpy.run_path(str(Path(__file__).with_name('verify-footage-precision.py')))['png']
env = dict(os.environ, PATH=str(ffmpeg.parent) + os.pathsep + os.environ['PATH'])

with tempfile.TemporaryDirectory(prefix='octavius-still-sweep-') as tmp:
    root = Path(tmp)
    png(root / 'source.png', 16)
    for name, codec, fmt in [
        ('rgb16.tiff', 'tiff', 'rgb48le'),
        ('rgb16.dpx', 'dpx', 'rgb48be'),
        ('rgb10.dpx', 'dpx', 'gbrp10le'),
        ('rgb12.dpx', 'dpx', 'gbrp12le'),
        ('float.exr', 'exr', 'gbrpf32le'),
        ('rgbe.hdr', 'hdr', 'gbrpf32le'),
    ]:
        if args.only and name != args.only:
            continue
        path = root / name
        subprocess.run([str(ffmpeg), '-v', 'error', '-y', '-i', str(root / 'source.png'),
                        '-frames:v', '1', '-c:v', codec, '-pix_fmt', fmt, '-update', '1', str(path)],
                       check=True, timeout=30, env=env)
        metadata = subprocess.run([str(ffprobe), '-v', 'error', '-show_entries',
                                   'stream=codec_name,pix_fmt,width,height', '-of', 'json', str(path)],
                                  check=True, capture_output=True, text=True, timeout=15, env=env)
        print(name, metadata.stdout, flush=True)
        subprocess.run([str(probe), str(path)], check=True, timeout=45, env=env)
