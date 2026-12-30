"""Independently inspect a completed synthetic full-length export."""
import argparse
import array
import json
import math
import subprocess


def output(*args):
    return subprocess.check_output(args, stderr=subprocess.PIPE)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("file")
    parser.add_argument("--ffmpeg", required=True)
    parser.add_argument("--ffprobe", required=True)
    parser.add_argument("--frames", required=True, type=int)
    parser.add_argument("--fps", required=True, type=float)
    parser.add_argument("--width", required=True, type=int)
    parser.add_argument("--height", required=True, type=int)
    args = parser.parse_args()
    probe = json.loads(output(args.ffprobe, "-v", "error", "-show_streams", "-show_frames",
                              "-show_entries", "stream=codec_type,codec_name,width,height,duration:frame=media_type,best_effort_timestamp_time",
                              "-of", "json", args.file))
    video = next(s for s in probe["streams"] if s["codec_type"] == "video")
    audio = next(s for s in probe["streams"] if s["codec_type"] == "audio")
    times = [float(f["best_effort_timestamp_time"]) for f in probe["frames"] if f["media_type"] == "video"]
    assert (video["width"], video["height"]) == (args.width, args.height)
    assert len(times) == args.frames, (len(times), args.frames)
    assert all(abs(t - i / args.fps) < 0.001 for i, t in enumerate(times)), times[:5]
    hashes = output(args.ffmpeg, "-v", "error", "-i", args.file, "-map", "0:v:0", "-f", "framemd5", "-").decode()
    frame_hashes = [line.rsplit(",", 1)[-1].strip() for line in hashes.splitlines() if line and not line.startswith("#")]
    assert len(frame_hashes) == args.frames and len(set(frame_hashes)) > 1
    pcm = array.array("f", output(args.ffmpeg, "-v", "error", "-i", args.file, "-map", "0:a:0", "-ac", "1", "-ar", "48000", "-f", "f32le", "-"))
    duration = len(pcm) / 48000
    rms = math.sqrt(sum(x * x for x in pcm) / len(pcm))
    assert abs(duration - args.frames / args.fps) < 0.10, duration
    assert rms > 0.0001, rms
    print(json.dumps({"video": video, "audio": audio, "frames": len(times), "unique_frames": len(set(frame_hashes)),
                      "last_frame_seconds": times[-1], "decoded_audio_seconds": duration, "audio_rms": rms}, indent=2))


if __name__ == "__main__":
    main()
