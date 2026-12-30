"""Run a matched native IPC segmentation test on a deterministic moving subject."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

with tempfile.TemporaryDirectory(prefix="octavius-mask-time-") as directory:
    path = Path(directory) / "subject.mkv"
    width, height = 160, 96
    frames = bytearray()
    for frame in range(100):
        left = 34 if frame < 50 else 86
        for y in range(height):
            for x in range(width):
                frames.extend((240, 210, 160) if left <= x < left + 40 and 24 <= y < 72
                              else (18, 32, 48))
    subprocess.run([sys.argv[2], "-v", "error", "-y", "-f", "rawvideo",
                    "-pixel_format", "rgb24", "-video_size", f"{width}x{height}",
                    "-framerate", "25", "-i", "pipe:0", "-c:v", "ffv1",
                    "-pix_fmt", "yuv420p", str(path)], input=frames, check=True)
    env = dict(os.environ, OCTAVIUS_AUDIT_MASK_SOURCE=str(path),
               OCTAVIUS_AUDIT_MASK_CAPTURE=str(Path(directory) / "decoded.txt"))
    subprocess.run([sys.argv[1], "--exact",
                    "tests::fenced_ipc_audit::mask_selection_source_time",
                    "--ignored", "--nocapture", "--test-threads=1"], env=env, check=True)
