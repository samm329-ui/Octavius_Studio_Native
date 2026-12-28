"""Compare sampled desktop luma and WASAPI envelope on wall-clock arrival times.

These are not hardware scanout or audio-device timestamps. Match nearest pulses
only after inspecting both series for a stable one-second cadence.
"""
import argparse
import csv
import re
import statistics
from pathlib import Path

p = argparse.ArgumentParser()
p.add_argument("audio", type=Path)
p.add_argument("video", type=Path)
a = p.parse_args()
with a.audio.open(encoding="utf-8") as f:
    anchor = int(re.search(r"wall_anchor_us=(\d+)", f.readline()).group(1))
    audio = [(anchor + int(r["callback_elapsed_us"]), float(r["rms"]))
             for r in csv.DictReader(f)]
with a.video.open(encoding="utf-8") as f:
    video = [(int(r["pipe_read_wall_us"]), float(r["mean_luma"]))
             for r in csv.DictReader(f)]

def pulses(samples, threshold):
    groups = []
    for t, v in samples:
        if v <= threshold:
            continue
        if not groups or t - groups[-1][-1] > 150_000:
            groups.append([])
        groups[-1].append(t)
    return groups

ap, vp = pulses(audio, .02), pulses(video, 150)
def describe(name, groups):
    starts = [g[0] for g in groups]
    intervals = [(b-a)/1000 for a,b in zip(starts, starts[1:])]
    print(name, "pulses", len(groups), "interval_ms", [round(x, 2) for x in intervals])
    return starts

ats, vts = describe("audio", ap), describe("video", vp)
if len(ats) >= 3 and len(vts) >= 3:
    offsets = [(v - min(ats, key=lambda t: abs(t-v)))/1000 for v in vts]
    print("video-minus-nearest-audio arrival_ms", [round(x, 2) for x in offsets])
    print("median_ms", round(statistics.median(offsets), 2),
          "range_ms", round(max(offsets)-min(offsets), 2))
else:
    print("Insufficient pulses for offset estimation")
