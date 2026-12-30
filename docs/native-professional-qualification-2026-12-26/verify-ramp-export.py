"""Compare decoded exports at an equivalent frame position."""
import subprocess
import sys
import tempfile
import os
from pathlib import Path
import numpy as np

native, ffmpeg = sys.argv[1:3]
with tempfile.TemporaryDirectory(prefix="octavius-ramp-export-") as temp:
    folder = Path(temp)
    subprocess.run([ffmpeg, "-v", "error", "-f", "lavfi", "-i",
                    "testsrc2=size=320x180:rate=30:duration=2", "-c:v", "ffv1",
                    "-pix_fmt", "yuv420p", str(folder / "source.mkv")], check=True)
    frames = {}
    for mode in ("ramp", "scene", "reference"):
        subprocess.run([native, str(folder), mode], check=True, timeout=180)
        raw = subprocess.check_output([ffmpeg, "-v", "error", "-i", str(folder / (mode + ".mp4")),
            "-vf", r"select=eq(n\,15)", "-fps_mode", "passthrough", "-frames:v", "1",
            "-pix_fmt", "rgba", "-f", "rawvideo", "-"])
        frames[mode] = np.frombuffer(raw, dtype=np.uint8).astype(np.int16)
        assert frames[mode].size == 320 * 180 * 4
    for mode in ("scene", "reference"):
        print("decoded_export_mae", mode, float(np.abs(frames["ramp"] - frames[mode]).mean()))
    if len(sys.argv) > 3:
        subprocess.run([sys.argv[3]], env=dict(os.environ,
            OCTAVIUS_AUDIT_SPLIT_PROJECT=str(folder / "split-project.json")),
            stdout=subprocess.DEVNULL, check=True, timeout=120)
        subprocess.run([native, str(folder), "split"], check=True, timeout=180)
        def decode_at(name, index):
            raw = subprocess.check_output([ffmpeg, "-v", "error", "-i", str(folder / (name + ".mp4")),
                "-vf", rf"select=eq(n\,{index})", "-fps_mode", "passthrough", "-frames:v", "1",
                "-pix_fmt", "rgba", "-f", "rawvideo", "-"])
            values = np.frombuffer(raw, dtype=np.uint8).astype(np.int16)
            assert values.size == 320 * 180 * 4
            return values
        before = decode_at("ramp", 23)
        after = decode_at("split", 44)
        print("decoded_split_export_mae", float(np.abs(before - after).mean()))
