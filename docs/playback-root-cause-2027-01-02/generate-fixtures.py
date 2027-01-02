"""Generate synthetic RGB and log-encoded test media. Requires NumPy and FFmpeg."""
import argparse
from pathlib import Path
import subprocess

import numpy as np


def generate(out: Path, depth: int, log: bool, seconds: int, raw: bool = False):
    width, height, fps = 640, 360, 24
    pix = "rgb48le" if depth == 16 else "rgb24"
    codec = ["-c:v", "rawvideo", "-pix_fmt", pix, "-f", "nut"] if raw else [
        "-c:v", "ffv1", "-level", "3", "-pix_fmt", "gbrp16le" if depth == 16 else "bgr0"]
    cmd = ["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-f", "rawvideo",
           "-pixel_format", pix, "-video_size", f"{width}x{height}", "-framerate", str(fps),
           "-i", "pipe:0", "-an", *codec, str(out)]
    x = np.linspace(0, 1, width, dtype=np.float32)[None, :]
    y = np.linspace(0, 1, height, dtype=np.float32)[:, None]
    proc = subprocess.Popen(cmd, stdin=subprocess.PIPE)
    try:
        for frame in range(seconds * fps):
            phase = frame / fps
            rgb = np.stack(np.broadcast_arrays(
                (x + phase * .07) % 1, (y + phase * .04) % 1,
                (x * .55 + y * .45 + phase * .03) % 1), axis=-1)
            if log:
                rgb = np.log1p(15 * rgb) / np.log(16)
            data = np.rint(rgb * (65535 if depth == 16 else 255)).astype("<u2" if depth == 16 else "u1")
            proc.stdin.write(data.tobytes())
    finally:
        proc.stdin.close()
    if proc.wait() != 0:
        raise RuntimeError("FFmpeg fixture encoding failed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    args.directory.mkdir(parents=True, exist_ok=True)
    generate(args.directory / "rgb8-60s.mkv", 8, False, 60)
    generate(args.directory / "rgb16-log-60s.mkv", 16, True, 60)
    generate(args.directory / "rgb16-raw-5s.nut", 16, False, 5, raw=True)
    subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-i",
        str(args.directory / "rgb16-log-60s.mkv"), "-t", "3", "-vf",
        "scale=320:180,fps=12,format=gbrpf32le", "-c:v", "exr", "-format", "half",
        "-compression", "zip1", str(args.directory / "float16-3s.mkv")], check=True)
