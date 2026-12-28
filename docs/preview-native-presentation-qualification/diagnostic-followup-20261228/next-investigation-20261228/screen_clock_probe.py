"""Sample desktop luma only; QPC is read-arrival time, not scanout time."""
import csv, subprocess, sys, time

cmd = ["ffmpeg", "-hide_banner", "-loglevel", "error", "-f", "gdigrab",
       "-draw_mouse", "0", "-offset_x", "600", "-offset_y", "220",
       "-video_size", "32x32", "-framerate", "30", "-i", "desktop",
       "-t", sys.argv[2], "-vf", "format=gray", "-flush_packets", "1",
       "-f", "rawvideo", "pipe:1"]
with open(sys.argv[1], "x", newline="") as out:
    w = csv.writer(out)
    w.writerow(["read_qpc_us", "mean_luma"])
    p = subprocess.Popen(cmd, stdout=subprocess.PIPE, bufsize=0)
    try:
        while True:
            data = bytearray()
            while len(data) < 1024:
                part = p.stdout.read(1024 - len(data))
                if not part:
                    break
                data.extend(part)
            if len(data) != 1024:
                break
            w.writerow([time.perf_counter_ns() // 1000, round(sum(data)/1024, 3)])
    finally:
        p.stdout.close()
        if p.wait():
            raise SystemExit("desktop capture failed")
