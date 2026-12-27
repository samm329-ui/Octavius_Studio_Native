"""Isolate FFmpeg RGBA-to-ProRes range conversion with a known ramp."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import numpy as np

ffmpeg, ffprobe = sys.argv[1:3]


def run(args, data=None):
    return subprocess.run(args, input=data, capture_output=True, check=True, timeout=60).stdout


with tempfile.TemporaryDirectory(prefix="octavius-prores-range-") as temp:
    width, height = 1024, 128
    row = np.round(np.linspace(0, 255, width)).astype(np.uint8)
    rgba = np.empty((height, width, 4), dtype=np.uint8)
    rgba[:, :, :3] = row[None, :, None]
    rgba[:, :, 3] = 255
    for name, color_range, scale in (
        ("pc", "pc", []),
        ("tv", "tv", []),
        ("explicit_limited", "tv", ["-vf", "scale=in_range=full:out_range=limited:out_color_matrix=bt709"]),
    ):
        output = str(Path(temp) / f"{name}.mov")
        run([ffmpeg, "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s",
             f"{width}x{height}", "-framerate", "30", "-i", "pipe:0", "-c:v", "prores_ks",
             "-profile:v", "3", "-pix_fmt", "yuv422p10le", "-sws_flags", "area", *scale,
             "-color_range", color_range, output], rgba.tobytes())
        meta = json.loads(run([ffprobe, "-v", "error", "-select_streams", "v:0", "-show_entries",
                               "stream=pix_fmt,color_range,color_space", "-of", "json", output]))["streams"][0]
        raw = run([ffmpeg, "-v", "error", "-i", output, "-frames:v", "1", "-pix_fmt", "yuv444p10le",
                   "-f", "rawvideo", "-"])
        y = np.frombuffer(raw, dtype="<u2", count=width * height).reshape(height, width)
        errors = {}
        for interpretation in ("full", "limited"):
            raw = run([ffmpeg, "-v", "error", "-i", output, "-frames:v", "1", "-vf",
                       f"scale=in_range={interpretation}:out_range=full:in_color_matrix=bt709,format=rgb24",
                       "-f", "rawvideo", "-"])
            rgb = np.frombuffer(raw, dtype=np.uint8).reshape(height, width, 3)
            errors[interpretation] = float(np.abs(rgb[:, :, 0].astype(float) - row[None, :]).mean())
        print(name, json.dumps(meta), "y10_samples", y[height // 2, [0, 128, 256, 512, 768, 1023]].tolist(),
              "red_mae", json.dumps(errors), flush=True)
