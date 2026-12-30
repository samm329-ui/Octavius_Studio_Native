"""Trace AAC priming through direct FFmpeg and Octavius PCM dumps.

Usage: python trace-aac-priming.py <two-streams.m4a> <dump-directory> <ffmpeg>
"""
import subprocess
import sys
from pathlib import Path
import numpy as np

media, root, ffmpeg = sys.argv[1:]
root = Path(root)
for stream in range(2):
    native = {b: np.fromfile(root / f"{stream}-{b}-full.f32", dtype="<f4").astype(float)
              for b in ("symphonia", "ffmpeg")}
    for label, filters in (("direct", []), ("timestamp-filter", ["-af", "aresample=async=1:min_hard_comp=0.000001:first_pts=0"])):
        cmd = [ffmpeg, "-hide_banner", "-loglevel", "error", "-i", media,
               "-map", f"0:a:{stream}", *filters, "-f", "f32le", "-acodec", "pcm_f32le", "pipe:1"]
        data = np.frombuffer(subprocess.check_output(cmd), dtype="<f4").astype(float)
        for backend, samples in native.items():
            # For broadband fixtures, correlate a middle window to avoid edge effects.
            start, stop, radius = 3000, min(16000, len(samples)-2048, len(data)-2048), 2048
            a = samples[start:stop]
            error, lag = min((float(np.mean((a-data[start+d:stop+d])**2)), d)
                             for d in range(-radius, radius+1))
            print(f"stream={stream} {backend} vs {label} frames={len(samples)}/{len(data)} "
                  f"direct_index_offset={lag} aligned_rmse={error**0.5:.9g}")
        if label == "timestamp-filter":
            for seek in ("before", "after"):
                base = [ffmpeg, "-hide_banner", "-loglevel", "error"]
                if seek == "before":
                    base += ["-ss", "0.1"]
                base += ["-i", media]
                if seek == "after":
                    base += ["-ss", "0.1"]
                base += ["-map", f"0:a:{stream}", *filters, "-t", "0.2",
                         "-f", "f32le", "-acodec", "pcm_f32le", "pipe:1"]
                seeked = np.frombuffer(subprocess.check_output(base), dtype="<f4").astype(float)
                reference = data[4410:4410+len(seeked)]
                n = min(len(reference), len(seeked))
                print(f"stream={stream} seek={seek} filter=timestamp frames={n} "
                      f"slice_rmse={np.sqrt(np.mean((seeked[:n]-reference[:n])**2)):.9g}")
                if seek == "before":
                    native_range = np.fromfile(root / f"{stream}-ffmpeg-range.f32", dtype="<f4").astype(float)
                    exact = [ffmpeg, "-hide_banner", "-loglevel", "error", "-ss", "0.100000",
                             "-i", media, "-af", "aresample=async=1:min_hard_comp=0.000001:first_pts=0,atrim=end_sample=8820",
                             "-vn", "-map", f"0:a:{stream}", "-f", "f32le", "-acodec", "pcm_f32le", "pipe:1"]
                    exact = np.frombuffer(subprocess.check_output(exact), dtype="<f4").astype(float)
                    n = min(len(native_range), len(exact))
                    print(f"stream={stream} native_range_vs_direct_seek_rmse="
                          f"{np.sqrt(np.mean((native_range[:n]-exact[:n])**2)):.9g}")
