"""Compare a disposable marked-range export against its full export."""
import argparse
import array
import json
import math
import re
import subprocess
from fractions import Fraction

parser = argparse.ArgumentParser()
parser.add_argument("full")
parser.add_argument("window")
parser.add_argument("--start", type=int, default=12)
parser.add_argument("--end", type=int, default=36)
parser.add_argument("--rate", default="24000/1001")
parser.add_argument("--source", help="Optional unprocessed source video for an independent comparison")
args = parser.parse_args()
rate = Fraction(args.rate)

def run(command):
    return subprocess.run(command, check=True, capture_output=True)

def psnr(start, end, reference=None):
    filters = (f"[0:v]trim=start_frame={start}:end_frame={end},setpts=PTS-STARTPTS[ref];"
               "[1:v]setpts=PTS-STARTPTS[out];[ref][out]psnr")
    result = run(["ffmpeg", "-hide_banner", "-i", reference or args.full, "-i", args.window,
                  "-filter_complex", filters, "-an", "-f", "null", "-"])
    return float(re.search(rb"average:([\d.]+)", result.stderr).group(1))

def audio(path):
    data = run(["ffmpeg", "-v", "error", "-i", path, "-map", "0:a:0", "-f", "f32le", "-"]).stdout
    samples = array.array("f")
    samples.frombytes(data)
    return samples

full, window = audio(args.full), audio(args.window)
# Fixture is stereo at 48 kHz. Compare the first half-second of the window.
offset = int(Fraction(args.start * 48000, 1) / rate) * 2
count = min(48000, len(window), len(full) - offset)
def error(start):
    return math.sqrt(sum((full[start+i] - window[i])**2 for i in range(count)) / count)

probe = json.loads(run(["ffprobe", "-v", "error", "-select_streams", "v:0",
                        "-show_entries", "frame=best_effort_timestamp_time", "-of", "json", args.window]).stdout)
assert len(probe["frames"]) == args.end - args.start
correct_psnr = psnr(args.start, args.end)
zero_psnr = psnr(0, args.end - args.start)
correct_error, zero_error = error(offset), error(0)
print(f"correct_window_psnr={correct_psnr:.6f} zero_window_psnr={zero_psnr:.6f}")
print(f"audio_interleaved_offset={offset} correct_rms_error={correct_error:.9f} zero_rms_error={zero_error:.9f}")
assert correct_psnr > zero_psnr and correct_error < zero_error
if args.source:
    source_correct, source_zero = psnr(args.start, args.end, args.source), psnr(0, args.end - args.start, args.source)
    print(f"source_window_psnr={source_correct:.6f} source_zero_psnr={source_zero:.6f}")
    assert source_correct > source_zero
