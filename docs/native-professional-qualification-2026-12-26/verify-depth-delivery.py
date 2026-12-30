"""Compare 10-bit source and independently decoded delivery ramps."""
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import numpy as np

native, ffmpeg, ffprobe = (str(Path(x).resolve()) for x in sys.argv[1:4])


def run(args, **kwargs):
    return subprocess.run(args, check=True, capture_output=True, timeout=120, **kwargs).stdout


with tempfile.TemporaryDirectory(prefix="octavius-depth-delivery-") as temp:
    root = Path(temp)
    w, h = 1024, int(os.environ.get("OCTAVIUS_DEPTH_HEIGHT", "128"))
    os.environ["OCTAVIUS_DEPTH_HEIGHT"] = str(h)
    pattern = os.environ.get("OCTAVIUS_DEPTH_PATTERN", "ramp")
    y = b"".join(struct.pack("<H", round(64 + x * 876 / (w - 1)))
                 for _ in range(h) for x in range(w))
    uv = struct.pack("<H", 512) * (w * h)
    if pattern == "patches":
        patches = [(400, 400, 700), (600, 680, 400), (200, 750, 500), (700, 450, 550),
                   (64, 512, 512), (940, 512, 512), (500, 512, 512), (350, 600, 600)]
        planes = [b"".join(struct.pack("<H", patches[x // 128][p])
                           for _ in range(h) for x in range(w)) for p in range(3)]
        frame = b"".join(planes)
    elif pattern == "ramp":
        frame = y + uv + uv
    else:
        raise ValueError("Unknown pattern: " + pattern)
    (root / "source.yuv").write_bytes(frame * 3)
    run([ffmpeg, "-v", "error", "-y", "-f", "rawvideo", "-pixel_format", "yuv444p10le",
         "-video_size", f"{w}x{h}", "-framerate", "30", "-color_range", "tv",
         "-colorspace", "bt709", "-color_trc", "bt709", "-color_primaries", "bt709", "-i", str(root / "source.yuv"),
         "-c:v", "ffv1", "-color_range", "tv", "-colorspace", "bt709",
         "-color_trc", "bt709", "-color_primaries", "bt709", str(root / "ramp.mkv")])
    decoded_source = run([ffmpeg, "-v", "error", "-i", str(root / "ramp.mkv"), "-frames:v", "1",
                          "-pix_fmt", "yuv444p10le", "-f", "rawvideo", "-"])
    assert decoded_source == frame, "Lossless source changed before native decoding"
    source = np.frombuffer(frame, dtype="<u2", count=w*h).reshape(h, w)
    print("pattern", pattern, "source_bytes_verified", len(decoded_source), flush=True)
    print("source_luma_levels", len(np.unique(source)), flush=True)
    failures = []
    for codec, ext in (("prores", "mov"), ("prores_limited", "mov"), ("hevc", "mp4"), ("dnxhr", "mov")):
        if codec not in os.environ.get("OCTAVIUS_DEPTH_CODECS", "prores,prores_limited,hevc,dnxhr").split(","):
            continue
        proc = subprocess.run([native, str(root), codec], capture_output=True, timeout=120)
        text = (proc.stdout + proc.stderr).decode(errors="replace")
        for line in text.splitlines():
            if line.startswith(("config ", "range ", "canonical ", "working ", "reconstructed_", "export ")):
                print(codec, line, flush=True)
        out = root / f"{codec}.{ext}"
        print(codec, "exit", proc.returncode, "output_exists", out.exists(), flush=True)
        if os.environ.get("OCTAVIUS_DEPTH_CONFIG_ONLY") and proc.returncode == 0:
            continue
        if proc.returncode or not out.exists():
            failures.append(codec)
            print(codec, "diagnostic", text[-1000:], flush=True)
            continue
        meta = json.loads(run([ffprobe, "-v", "error", "-select_streams", "v:0",
            "-show_entries", "stream=codec_name,pix_fmt,color_range,color_space,color_transfer,color_primaries,nb_frames",
            "-of", "json", str(out)]))["streams"][0]
        if pattern == "patches":
            samples = [64 + 128 * i for i in range(8)]
            boundary = np.array(json.loads((root / f"{codec}-boundary-rgb.json").read_text()), dtype=float)
            for matrix in ("bt709", "bt601"):
                for value_range in ("full", "limited"):
                    raw = run([ffmpeg, "-v", "error", "-i", str(out), "-frames:v", "1", "-vf",
                        f"scale=in_range={value_range}:out_range=full:in_color_matrix={matrix},format=rgb24",
                        "-f", "rawvideo", "-"])
                    rgb = np.frombuffer(raw, dtype=np.uint8).reshape(h, w, 3)[h//2, samples].astype(float)
                    print(codec, "patches", matrix, value_range, "metadata", json.dumps(meta),
                          "boundary", boundary.astype(int).tolist(), "decoded", rgb.astype(int).tolist(),
                          "mae", float(np.abs(rgb-boundary).mean()),
                          "max", float(np.abs(rgb-boundary).max()), flush=True)
            continue
        raw = run([ffmpeg, "-v", "error", "-i", str(out), "-frames:v", "1",
                   "-pix_fmt", "yuv444p10le", "-f", "rawvideo", "-"])
        actual = np.frombuffer(raw, dtype="<u2", count=w*h).reshape(h, w)
        columns = np.median(actual, axis=0)
        input_range = "full" if meta.get("color_range") == "pc" else "limited"
        rgb = run([ffmpeg, "-v", "error", "-i", str(out), "-frames:v", "1", "-vf",
                   f"scale=in_range={input_range}:out_range=full:in_color_matrix=bt709,format=rgb24",
                   "-f", "rawvideo", "-"])
        rgb = np.frombuffer(rgb, dtype=np.uint8).reshape(h, w, 3)
        boundary = np.array(json.loads((root / f"{codec}-boundary.json").read_text()), dtype=float)
        boundary_error = np.abs(rgb[:, :, 0].astype(float) - boundary[None, :])
        sample_x = [0, 128, 256, 512, 768, 1023]
        print(codec, "samples_x", sample_x, "boundary_red", boundary[sample_x].astype(int).tolist(),
              "decoded_red", rgb[h//2, sample_x, 0].tolist(),
              "decoded_y10", actual[h//2, sample_x].tolist(), flush=True)
        alternate = "limited" if input_range == "full" else "full"
        alt_raw = run([ffmpeg, "-v", "error", "-i", str(out), "-frames:v", "1", "-vf",
                       f"scale=in_range={alternate}:out_range=full:in_color_matrix=bt709,format=rgb24",
                       "-f", "rawvideo", "-"])
        alt = np.frombuffer(alt_raw, dtype=np.uint8).reshape(h, w, 3)
        alt_error = np.abs(alt[:, :, 0].astype(float) - boundary[None, :])
        print(codec, "metadata", json.dumps(meta), "luma_column_levels", len(np.unique(columns)),
              "source_luma_levels", len(np.unique(source)),
              "raw_code_mae", float(np.mean(np.abs(actual.astype(float) - source))),
              "reconstructed_boundary_rgb8_levels", len(np.unique(boundary)),
              "decoded_vs_boundary_red_mae", float(np.mean(boundary_error)),
              "decoded_vs_boundary_red_p95", float(np.percentile(boundary_error, 95)),
              "alternate_range", alternate, "alternate_red_mae", float(np.mean(alt_error)),
              flush=True)
    if failures:
        raise SystemExit("Delivery probes failed: " + ", ".join(failures))
