"""Compare matched first-frame captures from the 4K geometry probe and export.

Requires Pillow, NumPy and ffmpeg on PATH. The supplied source and export must
share the same first frame and dimensions. Raw decoder captures are RGBA8.
"""
import argparse
from pathlib import Path
import subprocess

import numpy as np
from PIL import Image


def decode_first(path, size):
    data = subprocess.run(
        ["ffmpeg", "-v", "error", "-threads", "2", "-i", str(path),
         "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgba", "-"],
        check=True, capture_output=True,
    ).stdout
    assert len(data) == size[0] * size[1] * 4
    return Image.frombytes("RGBA", size, data)


def compare(a, b):
    assert a.size == b.size
    # Keep float intermediates small on memory-constrained hosts.
    total, count = 0.0, 0
    for y in range(0, a.height, 64):
        box = (0, y, a.width, min(y + 64, a.height))
        x = np.asarray(a.crop(box), dtype=np.int16)[:, :, :3]
        z = np.asarray(b.crop(box), dtype=np.int16)[:, :, :3]
        delta = (x - z).astype(np.float64)
        total += float(np.sum(delta * delta))
        count += delta.size
    mse = total / count
    return {"mse_rgb": mse, "psnr_rgb_db": float("inf") if mse == 0 else 10 * np.log10(255**2 / mse)}


if __name__ == "__main__":
    import json
    parser = argparse.ArgumentParser()
    parser.add_argument("source", type=Path)
    parser.add_argument("export", type=Path)
    parser.add_argument("captures", type=Path)
    args = parser.parse_args()
    size = (3840, 2160)
    source = decode_first(args.source, size)
    exported = decode_first(args.export, size)
    full = Image.frombytes("RGBA", size, (args.captures / "full.rgba").read_bytes())
    default = Image.frombytes("RGBA", (1920, 1080), (args.captures / "default.rgba").read_bytes())
    enlarged = default.resize(size, Image.Resampling.BILINEAR)
    for label, a, b in (
        ("full_vs_source", full, source),
        ("enlarged_default_vs_source", enlarged, source),
        ("export_vs_source", exported, source),
        ("export_vs_enlarged_default", exported, enlarged),
        ("export_vs_full", exported, full),
    ):
        print(label, json.dumps(compare(a, b)))
