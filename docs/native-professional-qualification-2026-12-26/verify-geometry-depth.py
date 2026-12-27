"""Compare geometry across native export profiles on tagged 10-bit footage."""
import subprocess
import sys
import tempfile
from pathlib import Path
import numpy as np

native, ffmpeg = sys.argv[1:3]
with tempfile.TemporaryDirectory(prefix="octavius-geometry-depth-") as temp:
    folder = Path(temp)
    subprocess.run([ffmpeg, "-v", "error", "-f", "lavfi", "-i",
        "color=black:size=320x180:rate=30:duration=1", "-vf",
        "drawbox=x=100:y=50:w=60:h=40:color=red:t=fill,format=yuv444p10le",
        "-c:v", "ffv1", "-color_primaries", "bt709", "-color_trc", "bt709",
        "-colorspace", "bt709", str(folder / "source.mkv")], check=True)
    for profile in ("rgba8", "fp16"):
        subprocess.run([native, str(folder), profile], check=True, timeout=120)
        images = {}
        for name in ("base", "translate", "scale", "combined", "flip", "rotate"):
            a = np.fromfile(folder / (name + ".rgba"), dtype=np.uint8).reshape(180, 320, 4)
            images[name] = a
            y, x = np.where((a[:, :, 0] > 150) & (a[:, :, 1] < 90) & (a[:, :, 2] < 90))
            print("depth_bbox", profile, name, (int(x.min()), int(y.min()), int(x.max()), int(y.max())), flush=True)
        for shift in (-1, 0, 1):
            a = images["flip"][:, 1:-1].astype(np.int16)
            b = images["base"][:, ::-1][:, 1+shift:319+shift].astype(np.int16)
            print("depth_flip", profile, shift, float(np.abs(a-b).mean()), flush=True)

        for name, ref in (("flip_y", images["base"][::-1]),
                          ("flip_xy", images["base"][::-1, ::-1])):
            actual = np.fromfile(folder / (name + ".rgba"), dtype=np.uint8).reshape(180, 320, 4)
            for dy in (-1, 0, 1):
                for dx in (-1, 0, 1):
                    a = actual[1:-1, 1:-1].astype(np.int16)
                    b = ref[1+dy:179+dy, 1+dx:319+dx].astype(np.int16)
                    print("depth_flip_axes", profile, name, dx, dy, float(np.abs(a-b).mean()), flush=True)
