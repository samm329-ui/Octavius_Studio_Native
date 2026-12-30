"""Compare a compressed source with its losslessly decoded control through one edit."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import numpy as np

native, ffmpeg, ffprobe = sys.argv[1:4]
cases = [
    ("avc-rgb8", ["-c:v", "libx264rgb", "-crf", "0", "-pix_fmt", "rgb24"], True),
    ("avc-yuv8", ["-c:v", "libx264", "-profile:v", "high", "-crf", "12", "-pix_fmt", "yuv420p"], False),
    ("hevc-main10", ["-c:v", "libx265", "-pix_fmt", "yuv420p10le",
                     "-x265-params", "pools=2:frame-threads=2:log-level=error"], False),
    ("vp9-10", ["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8",
                "-pix_fmt", "yuv444p10le"], False),
    ("av1-10", ["-c:v", "libaom-av1", "-cpu-used", "8", "-row-mt", "1",
                "-pix_fmt", "yuv420p10le"], False),
    ("prores-422-hq", ["-c:v", "prores_ks", "-profile:v", "3", "-pix_fmt", "yuv422p10le"], False),
    ("prores-4444", ["-c:v", "prores_ks", "-profile:v", "4", "-pix_fmt", "yuv444p10le"], False),
]


def run(args, **kwargs):
    return subprocess.run(args, check=True, capture_output=True, timeout=240, **kwargs).stdout


def info(path):
    return json.loads(run([ffprobe, "-v", "error", "-select_streams", "v:0", "-show_entries",
        "stream=codec_name,profile,pix_fmt,color_range,color_space,color_transfer,color_primaries",
        "-of", "json", str(path)]))["streams"][0]


def pixels(path, fmt):
    return run([ffmpeg, "-v", "error", "-threads", "1", "-i", str(path), "-pix_fmt", fmt,
                "-threads", "1", "-f", "rawvideo", "-"])


def rgb_trace(path):
    raw = path.read_bytes()
    size = 320 * 180
    if len(raw) == size * 4:
        return np.frombuffer(raw, dtype=np.uint8).reshape(180, 320, 4).astype(np.float64)
    if len(raw) == size * 8:
        return np.frombuffer(raw, dtype="<u2").reshape(180, 320, 4).astype(np.float64) / 257
    raise ValueError(f"Unexpected canonical frame length {len(raw)}")


def delivery_rgb(path):
    raw = run([ffmpeg, "-v", "error", "-i", str(path), "-frames:v", "1", "-vf",
               "scale=in_range=full:out_range=full:in_color_matrix=bt601,format=rgba",
               "-f", "rawvideo", "-"])
    return np.frombuffer(raw, dtype=np.uint8).reshape(180, 320, 4).astype(np.float64)


def edit(folder):
    env = dict(os.environ, OCTAVIUS_EDIT_TRACE="1")
    env.pop("OCTAVIUS_EDIT_MOTION", None)
    proc = subprocess.run([native, str(folder), "8"], env=env, capture_output=True, text=True, timeout=240)
    for line in proc.stdout.splitlines():
        if "edit_source_trace" in line or "edit_delivery_export" in line:
            print(line, flush=True)
    if proc.returncode:
        raise RuntimeError(f"native exit {proc.returncode}: {proc.stderr[-1600:]}")
    return (rgb_trace(folder / "trace-8-a.bin"), rgb_trace(folder / "trace-8-b.bin"),
            delivery_rgb(folder / "delivery8.mov"))


with tempfile.TemporaryDirectory(prefix="octavius-codec-edit-") as temp:
    root = Path(temp)
    failures = []
    for name, options, rgb in cases:
        if os.environ.get("OCTAVIUS_CODEC_CASE") and name != os.environ["OCTAVIUS_CODEC_CASE"]:
            continue
        encoded = root / name / "encoded"
        control = root / name / "control"
        encoded.mkdir(parents=True)
        control.mkdir()
        try:
            for filename, flip in (("source8.mkv", False), ("source10-b.mkv", True)):
                source = encoded / filename
                reference = control / filename
                filters = []
                if flip:
                    filters.append("hflip")
                if rgb:
                    filters.append("scale=in_color_matrix=bt709:in_range=tv:out_range=pc")
                    filters.append("format=rgb24")
                tags = ["-color_range", "pc" if rgb else "tv", "-colorspace", "rgb" if rgb else "bt709",
                        "-color_trc", "bt709", "-color_primaries", "bt709"]
                cmd = [ffmpeg, "-v", "error", "-filter_threads", "1", "-f", "lavfi", "-i",
                       "testsrc2=size=320x180:rate=30", "-frames:v", "30"]
                if filters:
                    cmd += ["-vf", ",".join(filters)]
                run(cmd + ["-threads", "2", *options, *tags, str(source)])
                metadata = info(source)
                fmt = metadata["pix_fmt"]
                control_fmt = "bgr0" if rgb else fmt
                run([ffmpeg, "-v", "error", "-i", str(source), "-c:v", "ffv1", "-pix_fmt",
                     control_fmt, *tags, str(reference)])
                compare_fmt = "rgb24" if rgb else fmt
                assert pixels(source, compare_fmt) == pixels(reference, compare_fmt), "control changed decoded samples"
                print("codec_fixture", name, filename, json.dumps(metadata), "lossless_control_verified", flush=True)
            a, b, delivered = edit(encoded)
            ca, cb, control_delivery = edit(control)
            print("codec_edit_comparison", name,
                  "canonical_a_rgb_mae", float(np.abs(a[:, :, :3] - ca[:, :, :3]).mean()),
                  "canonical_b_rgb_mae", float(np.abs(b[:, :, :3] - cb[:, :, :3]).mean()),
                  "delivery_rgb_mae", float(np.abs(delivered[:, :, :3] - control_delivery[:, :, :3]).mean()),
                  "delivery_rgb_max", float(np.abs(delivered[:, :, :3] - control_delivery[:, :, :3]).max()),
                  flush=True)
        except (subprocess.SubprocessError, RuntimeError, AssertionError, ValueError, OSError) as exc:
            detail = getattr(exc, "stderr", b"")
            print("codec_edit_unqualified", name, str(exc), str(detail)[-1600:], flush=True)
            failures.append(name)
    print("codec_edit_unqualified_cases", failures, flush=True)
    if failures:
        raise SystemExit(1)
