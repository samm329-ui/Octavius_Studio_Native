"""Probe timestamp gaps in generated or supplied Matroska audio.

The reference inserts silence at timestamp gaps. A reader may explicitly reject
an unsupported discontinuity. Successful reads are compared at timeline time.
"""
import argparse
from array import array
import json
import math
from pathlib import Path
import subprocess
import tempfile
import time

from qualify_persistent_gst_worker import Supervisor, runtime_env


def main():
    parser = argparse.ArgumentParser()
    for name in ("worker", "runtime", "ffmpeg", "output"):
        parser.add_argument("--" + name, required=True, type=Path)
    parser.add_argument("--source-dir", type=Path)
    parser.add_argument("--seek-ms", type=int, nargs="+")
    parser.add_argument("--long", action="store_true", help="Generate 190-second fixtures with a gap at 60 seconds")
    args = parser.parse_args()
    seeks = args.seek_ms or ([125, 59000, 59900, 60500, 61900, 62200, 120000, 180000, 59000]
                             if args.long else [125, 4000, 4900, 5500, 6900, 7200, 11000, 4000])
    duration, gap = (190, "60,62") if args.long else (14, "5,7")
    args.output.mkdir(parents=True, exist_ok=True)
    results = []
    with tempfile.TemporaryDirectory(prefix="octavius-mka-gap-") as tmp, \
            (args.output / "worker.log").open("wb") as log:
        root = Path(tmp)
        files = []
        for codec in ("flac", "libopus", "aac"):
            path = root / (codec + "-gap.mka")
            command = [str(args.ffmpeg.resolve()), "-v", "error", "-y", "-f", "lavfi",
                       "-i", f"anoisesrc=color=white:sample_rate=48000:duration={duration}:seed=31",
                       "-af", f"aselect='not(between(t,{gap}))'", "-c:a", codec, str(path)]
            proc = subprocess.run(command, capture_output=True, text=True)
            if proc.returncode:
                results.append({"case": codec, "fixture_error": proc.stderr[-1000:]})
            else:
                files.append(path)
        if args.source_dir:
            files.extend(p.resolve() for p in args.source_dir.iterdir()
                         if p.suffix.lower() in (".mka", ".mkv", ".webm"))
        worker = Supervisor(args.worker.resolve(), runtime_env(args.runtime.resolve(), root / "registry.bin"), log)
        try:
            for path in files:
                raw = subprocess.check_output([str(args.ffmpeg.resolve()), "-v", "error", "-i", str(path),
                    "-af", "aresample=48000:async=1:first_pts=0", "-ac", "1", "-f", "f32le", "-"])
                reference = array("f")
                reference.frombytes(raw)
                case = {"case": path.name, "seeks": []}
                for ms in seeks:
                    began = time.monotonic()
                    header, raw = worker.request(path, ms, ms + 250)
                    row = {"requested_ms": ms, "ok": header["ok"],
                           "wall_ms": round((time.monotonic() - began) * 1000, 2)}
                    if not header["ok"]:
                        row["error"] = header.get("error")
                    elif header["sample_rate"] != 48000 or header["channels"] != 1:
                        row["comparison"] = "unsupported reference format"
                    else:
                        row["reported_start_ms"] = header["start_ms"]
                        actual = array("f")
                        actual.frombytes(raw)
                        offset = round(ms * 48)
                        candidates = range(max(0, offset - 1024),
                                           min(len(reference) - len(actual), offset + 1024) + 1)
                        if actual and candidates:
                            best = min(candidates, key=lambda n: sum(
                                (actual[i] - reference[n+i])**2 for i in range(0, len(actual), 97)))
                            row["offset_samples"] = best - offset
                            row["rms_error"] = math.sqrt(sum(
                                (v-reference[best+i])**2 for i, v in enumerate(actual)) / len(actual))
                            energy = sum(v*v for v in actual)
                            reference_energy = sum(reference[best+i]**2 for i in range(len(actual)))
                            dot = sum(v*reference[best+i] for i, v in enumerate(actual))
                            row["correlation"] = dot / math.sqrt(energy*reference_energy) if energy*reference_energy else None
                        else:
                            row["comparison"] = "no comparable samples"
                    case["seeks"].append(row)
                results.append(case)
            worker.close(graceful=True)
        finally:
            worker.close()
    (args.output / "matroska-gaps.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(f"Recorded {len(results)} cases")


if __name__ == "__main__":
    main()
