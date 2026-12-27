"""Isolate default and explicit BT.709 RGBA-to-ProRes conversion."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import numpy as np

ffmpeg, ffprobe = sys.argv[1:3]
patches = np.array([[181, 78, 39], [105, 161, 244], [34, 28, 165], [201, 183, 152],
                    [0, 0, 0], [254, 254, 254], [126, 126, 126], [122, 67, 129]], dtype=np.uint8)


def run(args, data=None):
    return subprocess.run(args, input=data, capture_output=True, check=True, timeout=60).stdout


with tempfile.TemporaryDirectory(prefix="octavius-export-matrix-") as temp:
    rgba = np.full((128, 1024, 4), 255, dtype=np.uint8)
    rgba[:, :, :3] = np.repeat(patches, 128, axis=0)[None, :, :]
    for name, args in (("default", ["-color_range", "pc"]),
                       ("explicit709", ["-vf", "scale=in_range=full:out_range=limited:out_color_matrix=bt709",
                                        "-color_range", "tv", "-colorspace", "bt709", "-color_primaries", "bt709",
                                        "-color_trc", "iec61966-2-1"])):
        output = str(Path(temp) / f"{name}.mov")
        run([ffmpeg, "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", "1024x128",
             "-framerate", "30", "-i", "pipe:0", "-c:v", "prores_ks", "-profile:v", "3",
             "-pix_fmt", "yuv422p10le", "-sws_flags", "area", *args, output], rgba.tobytes())
        meta = json.loads(run([ffprobe, "-v", "error", "-select_streams", "v:0", "-show_entries",
                               "stream=pix_fmt,color_range,color_space,color_transfer,color_primaries",
                               "-of", "json", output]))["streams"][0]
        for matrix in ("bt709", "bt601"):
            for value_range in ("full", "limited"):
                raw = run([ffmpeg, "-v", "error", "-i", output, "-frames:v", "1", "-vf",
                           f"scale=in_range={value_range}:out_range=full:in_color_matrix={matrix},format=rgb24",
                           "-f", "rawvideo", "-"])
                rgb = np.frombuffer(raw, dtype=np.uint8).reshape(128, 1024, 3)[64, 64::128].astype(float)
                error = np.abs(rgb - patches.astype(float))
                print(name, matrix, value_range, "metadata", json.dumps(meta), "mae", float(error.mean()),
                      "max", float(error.max()), flush=True)
