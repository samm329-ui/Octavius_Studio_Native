"""Inspect two disposable exports with an independent FFmpeg/ffprobe pair."""
import argparse
import hashlib
import json
import math
import struct
import subprocess
from fractions import Fraction


def run(args):
    return subprocess.run(args, check=True, capture_output=True).stdout


def inspect(path, ffmpeg, ffprobe, rate):
    probe = json.loads(run([ffprobe, "-v", "error", "-show_streams", "-show_format", "-of", "json", path]))
    video = next(s for s in probe["streams"] if s["codec_type"] == "video")
    audio = next(s for s in probe["streams"] if s["codec_type"] == "audio")
    frames = json.loads(run([ffprobe, "-v", "error", "-select_streams", "v:0",
                             "-show_entries", "frame=best_effort_timestamp", "-of", "json", path]))["frames"]
    time_base = Fraction(video["time_base"])
    bad = sum(Fraction(int(f["best_effort_timestamp"])) * time_base != Fraction(i, 1) / rate
              for i, f in enumerate(frames))
    hashes = []
    for stream, extra in [("0:v:0", ["-c:v", "rawvideo"]), ("0:a:0", ["-c:a", "pcm_f32le"])]:
        hashes.append(run([ffmpeg, "-v", "error", "-i", path, "-map", stream, *extra,
                           "-f", "hash", "-hash", "sha256", "-"]).decode().strip())
    pcm = run([ffmpeg, "-v", "error", "-i", path, "-map", "0:a:0", "-f", "f32le", "-"])
    values = [v[0] for v in struct.iter_unpack("<f", pcm)]
    return {
        "video": {k: video.get(k) for k in ("codec_name", "width", "height", "time_base", "color_range",
                                               "color_space", "color_transfer", "color_primaries")},
        "audio": {k: audio.get(k) for k in ("codec_name", "sample_rate", "channels", "duration")},
        "video_frames": len(frames), "nonmatching_timestamps": bad,
        "decoded_video_sha256": hashes[0], "decoded_audio_f32_sha256": hashes[1],
        "audio_samples_interleaved": len(values), "audio_peak": max(map(abs, values), default=0),
        "audio_rms": math.sqrt(sum(v * v for v in values) / len(values)) if values else 0,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("outputs", nargs=2)
    parser.add_argument("--ffmpeg", default="ffmpeg")
    parser.add_argument("--ffprobe", default="ffprobe")
    parser.add_argument("--rate", default="30")
    args = parser.parse_args()
    results = [inspect(path, args.ffmpeg, args.ffprobe, Fraction(args.rate)) for path in args.outputs]
    print(json.dumps(results, indent=2))
    assert all(r["nonmatching_timestamps"] == 0 and r["video_frames"] > 0 and r["audio_rms"] > 0 for r in results)
    for key in ("decoded_video_sha256", "decoded_audio_f32_sha256", "video_frames"):
        assert results[0][key] == results[1][key], key
