"""Check decoded MOV samples using the actual native muxer audio arguments."""
import json
import math
import os
import re
import struct
import subprocess
import tempfile
import wave
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
BIN = ROOT / "apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin"
FFMPEG = str(BIN / "ffmpeg.exe")
FFPROBE = str(BIN / "ffprobe.exe")


def run(args, **kwargs):
    return subprocess.run(args, check=True, capture_output=True, **kwargs).stdout


output = run(["powershell", "-NoProfile", "-File", str(HERE / "run-export-profile-carry.ps1")],
             cwd=ROOT, text=True, encoding="utf-8", errors="replace")
match = re.search(r"requested_pcm_depth=24 audio_args=(\[.*\])", output)
if not match:
    raise RuntimeError("Native probe did not emit 24-bit request")
args = json.loads(match.group(1))
with tempfile.TemporaryDirectory(prefix="octavius-pcm-depth-") as temp:
    temp = Path(temp)
    source = temp / "source.wav"
    samples = [round(0.7 * (2**23 - 1) * math.sin(2 * math.pi * 997 * i / 48000))
               for i in range(4800)]
    # Stereo input matches the native channel setting.
    pcm = b"".join(v.to_bytes(3, "little", signed=True) * 2 for v in samples)
    with wave.open(str(source), "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(3)
        w.setframerate(48000)
        w.writeframes(pcm)
    reference = b"".join(struct.pack("<i", v << 8) * 2 for v in samples)
    for name, options in [("native-24-request", args),
                          ("24-bit-control", ["-c:a", "pcm_s24le", "-ar", "48000", "-ac", "2"])]:
        dest = temp / (name + ".mov")
        run([FFMPEG, "-v", "error", "-i", str(source), *options, str(dest)])
        meta = json.loads(run([FFPROBE, "-v", "error", "-show_streams", "-of", "json", str(dest)]))["streams"][0]
        decoded = run([FFMPEG, "-v", "error", "-i", str(dest), "-f", "s32le", "-c:a", "pcm_s32le", "-"])
        if len(decoded) != len(reference):
            raise AssertionError("Sample count changed")
        actual = struct.unpack("<" + "i" * (len(decoded) // 4), decoded)
        expected = struct.unpack("<" + "i" * (len(reference) // 4), reference)
        differences = sum(a != b for a, b in zip(actual, expected))
        print(json.dumps({"case": name, "codec": meta["codec_name"], "sample_fmt": meta["sample_fmt"],
                          "bits_per_sample": meta.get("bits_per_sample"), "samples": len(actual),
                          "different_samples": differences}))
        if name == "24-bit-control":
            assert differences == 0
        else:
            assert meta["codec_name"] == "pcm_s16le" and differences > 0
