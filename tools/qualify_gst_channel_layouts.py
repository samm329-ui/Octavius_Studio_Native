"""Compare channel ordering and capture GStreamer warnings per source process."""
import argparse
import json
import math
from array import array
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import uuid

from qualify_persistent_gst_worker import runtime_env


def fixture(path, channels, mask):
    rate = 48000
    samples = [int(8000 * math.sin(2 * math.pi * (271 + c * 137) * t / rate))
               for t in range(rate) for c in range(channels)]
    data = struct.pack("<" + str(len(samples)) + "h", *samples)
    fmt = struct.pack("<HHIIHHHHI", 0xfffe, channels, rate, rate * channels * 2,
                      channels * 2, 16, 22, 16, mask) + uuid.UUID(
                          "00000001-0000-0010-8000-00aa00389b71").bytes_le
    body = b"WAVEfmt " + struct.pack("<I", len(fmt)) + fmt + b"data" + struct.pack("<I", len(data)) + data
    path.write_bytes(b"RIFF" + struct.pack("<I", len(body)) + body)
    return samples


def run(worker, path, env, trace_path=None):
    request = json.dumps(dict(path=str(path), start_ms=125, end_ms=375)).encode()
    proc = subprocess.run([str(worker)], input=request, capture_output=True, env=env, timeout=45)
    if trace_path:
        trace_path.write_bytes(proc.stderr)
    warnings = [line for line in proc.stderr.decode(errors="replace").splitlines()
                if "GStreamer-Audio-WARNING" in line and "Invalid channel positions" in line]
    if proc.returncode:
        return {"exit": proc.returncode, "warnings": len(warnings),
                "error": proc.stderr.decode(errors="replace")[-2000:]}, None
    size = struct.unpack_from("<I", proc.stdout)[0]
    header = json.loads(proc.stdout[4:4 + size])
    raw = proc.stdout[4 + size:]
    return {"exit": 0, "warnings": len(warnings), **header}, struct.unpack("<" + str(len(raw)//4) + "f", raw)


def compare_reference(result, pcm, path, ffmpeg):
    raw = subprocess.check_output([str(ffmpeg.resolve()), "-v", "error", "-i",
                                   str(path), "-f", "f32le", "-"])
    reference = array("f")
    reference.frombytes(raw)
    channels = result["channels"]
    start = round(result["start_ms"] * result["sample_rate"] / 1000)
    frames = len(pcm) // channels
    offsets = range(max(0, start-2048), min(len(reference)//channels-frames, start+2048)+1)
    best = min(offsets, key=lambda n: sum((pcm[i*channels+c] - reference[(n+i)*channels+c])**2
               for i in range(0, frames, 173) for c in range(channels)))
    errors = [sum((pcm[i*channels+c] - reference[(best+i)*channels+c])**2
                  for i in range(frames)) / frames for c in range(channels)]
    result["reference_offset_samples"] = best-start
    result["reference_rms_per_channel"] = [v**0.5 for v in errors]
    if channels > 1:
        # Compare every output channel to every reference channel, so a
        # permutation cannot hide behind a whole-stream RMS measurement.
        matches = []
        for c in range(channels):
            scores = []
            energy = sum(pcm[i*channels+c]**2 for i in range(frames))
            for r in range(channels):
                ref_energy = sum(reference[(best+i)*channels+r]**2 for i in range(frames))
                dot = sum(pcm[i*channels+c] * reference[(best+i)*channels+r] for i in range(frames))
                scores.append(dot / (energy * ref_energy)**0.5 if energy * ref_energy > 1e-16 else 0)
            matches.append({"reference_channel": max(range(channels), key=lambda r: scores[r]),
                            "correlation": max(scores)})
        result["channel_matches"] = matches


def main():
    p = argparse.ArgumentParser()
    for name in ("worker", "runtime", "output"):
        p.add_argument("--" + name, type=Path, required=True)
    p.add_argument("--source-dir", type=Path)
    p.add_argument("--ffmpeg", type=Path)
    p.add_argument("--trace-dir", type=Path)
    a = p.parse_args()
    results = {}
    with tempfile.TemporaryDirectory(prefix="octavius-layout-") as tmp:
        root = Path(tmp)
        env = runtime_env(a.runtime.resolve(), root / "registry.bin")
        for label, channels, mask in [("mono", 1, 4), ("stereo", 2, 3),
                                      ("5.1-back", 6, 0x3f), ("5.1-side", 6, 0x60f),
                                      ("unpositioned-6", 6, 0)]:
            path = root / (label + ".wav")
            samples = fixture(path, channels, mask)
            result, pcm = run(a.worker.resolve(), path, env)
            if pcm is not None:
                expected = samples[6000 * channels:18000 * channels]
                result["max_sample_error"] = max(abs(x - y / 32768) for x, y in zip(pcm, expected))
                result["correct_length"] = len(pcm) == len(expected)
                result["channel_order_correct"] = result["correct_length"] and result["max_sample_error"] < 1e-5
            results[label] = result
            if a.ffmpeg and label in ("5.1-back", "5.1-side"):
                encoded = root / (label + ".m4a")
                subprocess.run([str(a.ffmpeg.resolve()), "-v", "error", "-y", "-i", str(path),
                                "-c:a", "aac", "-b:a", "512k", str(encoded)], check=True)
                source_env = env.copy()
                trace = None
                if a.trace_dir:
                    a.trace_dir.mkdir(parents=True, exist_ok=True)
                    source_env["OCTAVIUS_GST_AUDIO_DIAGNOSTICS"] = "1"
                    trace = a.trace_dir / (label + "-trace.log")
                result, pcm = run(a.worker.resolve(), encoded, source_env, trace)
                if pcm:
                    compare_reference(result, pcm, encoded, a.ffmpeg)
                results[label + "-aac"] = result
        if a.source_dir:
            for path in sorted(a.source_dir.glob("audio-*.m4a")):
                source_env = env.copy()
                trace = None
                if a.trace_dir:
                    a.trace_dir.mkdir(parents=True, exist_ok=True)
                    source_env["OCTAVIUS_GST_AUDIO_DIAGNOSTICS"] = "1"
                    trace = a.trace_dir / (path.stem + "-trace.log")
                result, pcm = run(a.worker.resolve(), path, source_env, trace)
                if pcm and a.ffmpeg:
                    compare_reference(result, pcm, path, a.ffmpeg)
                results[path.name] = result
    a.output.write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
