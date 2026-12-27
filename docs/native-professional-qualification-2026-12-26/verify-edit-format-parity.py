"""Compare identical edits on matched 8-, 10-, 12- and 16-bit video fixtures."""
from pathlib import Path
import json
import os
import subprocess
import sys
import tempfile

import numpy as np

native, ffmpeg = sys.argv[1:3]
delivery = len(sys.argv) > 3 and sys.argv[3] == "delivery"


def run(args):
    return subprocess.run(args, capture_output=True, check=True, timeout=180).stdout


with tempfile.TemporaryDirectory(prefix="octavius-edit-format-") as temp:
    root = Path(temp)
    y, x = np.indices((180, 320))
    planes = [32 + ((x // 20 + y // 20) % 8) * 23,
              104 + (x // 40 % 3) * 12, 104 + (y // 30 % 3) * 12]
    tags = ["-color_range", "tv", "-colorspace", "bt709", "-color_trc", "bt709",
            "-color_primaries", "bt709"]
    for depth in (8, 10, 12, 16):
        for suffix, source_planes in (("", planes), ("-b", [220-planes[0], planes[2], planes[1]])):
            fmt = "yuv444p" if depth == 8 else f"yuv444p{depth}le"
            moving = bool(os.environ.get("OCTAVIUS_EDIT_MOTION"))
            frames = []
            for index in range(30):
                current = [16 + ((x // 20 + y // 20) % 4) * 16 + index * 4,
                           source_planes[1], source_planes[2]] if moving and not suffix else source_planes
                if moving and suffix:
                    current = [220-(16 + ((x // 20 + y // 20) % 4) * 16 + index * 4),
                               source_planes[1], source_planes[2]]
                frames.append(b"".join((p.astype(np.uint8) if depth == 8 else
                    (p * (1 << (depth - 8))).astype("<u2")).tobytes() for p in current))
            frame = frames[0]
            raw = root / f"source{depth}{suffix}.yuv"
            raw.write_bytes(b"".join(frames))
            out = root / f"source{depth}{suffix}.mkv"
            run([ffmpeg, "-v", "error", "-y", "-f", "rawvideo", "-pixel_format", fmt,
                 "-video_size", "320x180", "-framerate", "30", *tags, "-i", str(raw),
                 "-c:v", "ffv1", *tags, str(out)])
            decoded = run([ffmpeg, "-v", "error", "-i", str(out), "-frames:v", "30" if moving else "1",
                           "-pix_fmt", fmt, "-f", "rawvideo", "-"])
            assert decoded == (b"".join(frames) if moving else frame), f"{depth}-bit source changed before native decoding"
            print("source", depth, suffix, "bytes_verified", len(decoded), flush=True)
    if delivery:
        decoded_frames = {}
        ffprobe = str(Path(ffmpeg).with_name("ffprobe.exe"))
        for depth in (8, 10, 12, 16):
            proc = subprocess.run([native, str(root), str(depth)], capture_output=True, text=True, timeout=240)
            print(proc.stdout, end="", flush=True)
            if proc.returncode:
                print(proc.stderr, flush=True)
                raise SystemExit(proc.returncode)
            if os.environ.get("OCTAVIUS_EDIT_MOTION"):
                for clip, source_depth, suffix, requested in (
                    ("a", depth, "", 250.0), ("b", 10 if depth == 8 else 8, "-b", 0.0)
                ):
                    pixel_format = "rgba" if source_depth == 8 else "rgba64le"
                    dtype = np.uint8 if source_depth == 8 else np.dtype("<u2")
                    scale = 1 if source_depth == 8 else 257
                    source = root / f"source{source_depth}{suffix}.mkv"
                    reference = run([ffmpeg, "-v", "error", "-i", str(source), "-frames:v", "30",
                                     "-pix_fmt", pixel_format, "-f", "rawvideo", "-"])
                    reference = np.frombuffer(reference, dtype=dtype).reshape(30, 180, 320, 4)
                    actual = np.fromfile(root / f"trace-{depth}-{clip}.bin", dtype=dtype).reshape(180, 320, 4)
                    errors = np.abs(reference[:, :, :, :3].astype(np.int32) -
                                    actual[None, :, :, :3].astype(np.int32)).mean(axis=(1, 2, 3)) / scale
                    nearest = np.argsort(errors)[:3]
                    timestamps = json.loads(run([ffprobe, "-v", "error", "-select_streams", "v:0",
                        "-show_entries", "frame=best_effort_timestamp_time", "-of", "json", str(source)]))["frames"]
                    pts = float(timestamps[int(nearest[0])]["best_effort_timestamp_time"]) * 1000
                    print("source_pixel_identity", depth, clip, "requested_ms", requested,
                          "closest_indices", nearest.tolist(), "closest_pts_ms", pts,
                          "rgb_mae_8bit", [float(errors[i]) for i in nearest], flush=True)
                    assert abs(pts-requested) <= 1000/30 + 1, "source frame outside one frame interval"
                    assert errors[nearest[0]] < errors[nearest[1]], "source frame identity is ambiguous"
                    assert errors[nearest[0]] == 0, "native pixels differ from every reference frame"
            path = root / f"delivery{depth}.mov"
            metadata = json.loads(run([ffprobe, "-v", "error", "-select_streams", "v:0", "-show_entries",
                "stream=codec_name,pix_fmt,color_range,color_space,nb_frames", "-of", "json", str(path)]))["streams"][0]
            raw = run([ffmpeg, "-v", "error", "-i", str(path), "-frames:v", "1", "-vf",
                "scale=in_range=full:out_range=full:in_color_matrix=bt601,format=rgba", "-f", "rawvideo", "-"])
            decoded = np.frombuffer(raw, dtype=np.uint8).reshape(180, 320, 4).astype(np.int16)
            boundary = np.fromfile(root / f"delivery{depth}.rgba", dtype=np.uint8).reshape(180, 320, 4).astype(np.int16)
            decoded_frames[depth] = decoded
            assert metadata["codec_name"] == "prores" and metadata["nb_frames"] == "1"
            error = np.abs(decoded[:, :, :3]-boundary[:, :, :3]).mean()
            print("delivery_compare", depth, "metadata", json.dumps(metadata),
                  "decoded_vs_reconstruction_rgb_mae", float(error),
                  "max", int(np.abs(decoded[:, :, :3]-boundary[:, :, :3]).max()), flush=True)
            assert error < 2, "delivery differs from reconstruction"
        for depth in (10, 12, 16):
            delta = np.abs(decoded_frames[8]-decoded_frames[depth])
            assert delta.mean() < 1 and delta.max() <= 6, (depth, "cross-depth delivery mismatch")
            print("delivery_cross_depth", depth, "mae", float(delta.mean()), "max", int(delta.max()), flush=True)
        raise SystemExit(0)
    proc = subprocess.run([native, str(root)], capture_output=True, text=True, timeout=240)
    print(proc.stdout, end="", flush=True)
    if proc.returncode:
        print(proc.stderr, flush=True)
        raise SystemExit(proc.returncode)
    for profile in ("Rgba8Fast", "Rgba16FloatQuality"):
        images = {}
        for depth in (8, 10, 12, 16):
            for case in ("base", "transform", "brightness", "keyframe", "retime", "mask", "transition", "mixed-transition"):
                images[depth, case] = np.fromfile(root / f"{profile}-{depth}-{case}.rgba",
                    dtype=np.uint8).reshape(180, 320, 4).astype(np.int16)
        for depth in (10, 12, 16):
            for case in ("base", "transform", "brightness", "keyframe", "retime", "mask", "transition", "mixed-transition"):
                a, b = images[8, case], images[depth, case]
                assert np.abs(a-b).max() <= 2, (profile, depth, case, "cross-depth mismatch")
                if case in ("transform", "brightness", "keyframe", "mask"):
                    assert np.abs(a-images[8, "base"]).mean() > 1, (profile, case, "edit had no effect")
                print("comparison", profile, depth, case, "cross_depth_mae", float(np.abs(a-b).mean()),
                      "cross_depth_max", int(np.abs(a-b).max()),
                      "edit_delta_8", float(np.abs(a-images[8, "base"]).mean()),
                      "edit_delta_other", float(np.abs(b-images[depth, "base"]).mean()), flush=True)
