"""Sample only mean luma in a small desktop region. No screen images are saved.

The callback time is a pipe-read timestamp, not a physical scanout timestamp.
Coordinates are physical desktop pixels. Check the monitor region before use.
"""
import argparse
import csv
import subprocess
import time

p = argparse.ArgumentParser()
p.add_argument("output")
p.add_argument("--x", type=int, default=820)
p.add_argument("--y", type=int, default=340)
p.add_argument("--seconds", type=int, default=18)
a = p.parse_args()
cmd = ["ffmpeg", "-hide_banner", "-loglevel", "error", "-f", "gdigrab",
       "-draw_mouse", "0", "-offset_x", str(a.x), "-offset_y", str(a.y),
       "-video_size", "32x32", "-framerate", "60", "-i", "desktop",
       "-t", str(a.seconds), "-vf", "format=gray", "-f", "rawvideo", "pipe:1"]
with open(a.output, "x", newline="", encoding="utf-8") as f:
    w = csv.writer(f)
    w.writerow(["pipe_read_wall_us", "mean_luma"])
    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE)
    try:
        while True:
            frame = proc.stdout.read(1024)
            if len(frame) != 1024:
                break
            w.writerow([time.time_ns() // 1000, round(sum(frame)/len(frame), 3)])
    finally:
        proc.stdout.close()
        code = proc.wait()
    if code:
        raise SystemExit(code)
