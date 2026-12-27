"""Trace the GStreamer provider on representative footage before edit qualification."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

import numpy as np

native, ffmpeg, ffprobe = sys.argv[1:4]
fixtures = [
    ("avc-rgb8", "mp4", ["-c:v", "libx264rgb", "-crf", "0", "-pix_fmt", "rgb24"]),
    ("avc-yuv8", "mp4", ["-c:v", "libx264", "-profile:v", "high", "-pix_fmt", "yuv420p"]),
    ("vp9-10", "mkv", ["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-pix_fmt", "yuv444p10le"]),
    ("av1-10", "mkv", ["-c:v", "libaom-av1", "-cpu-used", "8", "-row-mt", "1", "-pix_fmt", "yuv420p10le"]),
    ("prores-422", "mov", ["-c:v", "prores_ks", "-profile:v", "3", "-pix_fmt", "yuv422p10le"]),
]
def run(args, **kwargs):
    return subprocess.run(args, check=True, capture_output=True, timeout=120, **kwargs).stdout

with tempfile.TemporaryDirectory(prefix="octavius-extended-footage-") as tmp:
    root = Path(tmp)
    for name, ext, options in fixtures:
        folder = root / name
        folder.mkdir()
        path = folder / ("source." + ext)
        run([ffmpeg, "-v", "error", "-filter_threads", "1", "-f", "lavfi", "-i",
             "testsrc2=size=640x360:rate=30", "-t", "2", "-threads", "2", *options, str(path)])
        info = json.loads(run([ffprobe, "-v", "error", "-select_streams", "v:0",
            "-show_entries", "stream=codec_name,profile,pix_fmt", "-of", "json", str(path)]))
        print("extended_fixture", name, json.dumps(info), flush=True)
        if len(sys.argv) > 4:
            result = subprocess.run([sys.argv[4], str(path)], capture_output=True, text=True, timeout=120)
            print("extended_edit_scene", name, "exit", result.returncode, result.stdout, result.stderr, flush=True)
            continue
        raw = run([ffmpeg, "-v", "error", "-threads", "1", "-i", str(path),
                   "-fps_mode", "passthrough", "-threads", "1", "-pix_fmt", "rgba", "-f", "rawvideo", "-"])
        reference = np.frombuffer(raw, dtype=np.uint8).reshape(-1, 360, 640, 4)[:, ::8, ::8].astype(np.int16)
        env = dict(os.environ, OCTAVIUS_AUDIT_VFR_SOURCE=str(path),
                   OCTAVIUS_AUDIT_VFR_GSTREAMER="1", OCTAVIUS_AUDIT_VFR_TIMES="0,40,80,1500,1533,1000")
        result = subprocess.run([native, str(path)], env=env, capture_output=True, text=True, timeout=120)
        if result.returncode:
            print("extended_provider_exit", name, result.returncode, result.stderr[-1000:], flush=True)
            continue
        for line in result.stdout.splitlines():
            if "audit_vfr_error" in line:
                print(name, line, flush=True)
            match = re.search(r"audit_vfr_frame (\d+) ([\d.]+) ([\d.]+)", line)
            if match:
                index, requested, pts = match.groups()
                pixels = np.fromfile(folder / "frames" / f"{int(index):02}.rgba", dtype=np.uint8)
                if pixels.size == 360*640*8:
                    pixels = ((pixels.view("<u2").astype(np.uint32)+128)//257).astype(np.uint8)
                actual = pixels.reshape(360, 640, 4)[::8, ::8].astype(np.int16)
                distances = np.abs(reference - actual).mean(axis=(1, 2, 3))
                nearest = int(distances.argmin())
                # Treat a timestamp within 0.5 ms of a frame boundary as
                # that boundary, accounting for the millisecond request.
                expected = min(59, int((float(requested) + 0.5) * 30 / 1000))
                print("extended_delivery", name, requested, "pts", pts, "expected", expected,
                      "nearest", nearest, "mae", round(float(distances[nearest]), 4), flush=True)
