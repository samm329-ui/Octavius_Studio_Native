"""Qualify short and long Matroska seeks against a lossless reference."""
import argparse
from array import array
import json
from pathlib import Path
import subprocess
import tempfile
import time

from qualify_persistent_gst_worker import Supervisor, runtime_env


def main():
    p = argparse.ArgumentParser()
    for name in ("worker", "runtime", "ffmpeg", "output"):
        p.add_argument("--" + name, required=True, type=Path)
    a = p.parse_args()
    a.output.mkdir(parents=True, exist_ok=True)
    results = []
    with tempfile.TemporaryDirectory(prefix="octavius-long-mka-") as tmp, \
            (a.output / "long-matroska-stderr.log").open("wb") as log:
        root = Path(tmp)
        source = root / "long.mka"
        subprocess.run([str(a.ffmpeg.resolve()), "-v", "error", "-y", "-f", "lavfi", "-i",
                        "anoisesrc=color=white:sample_rate=48000:duration=190:seed=42",
                        "-c:a", "flac", str(source)], check=True, timeout=120)
        raw = subprocess.check_output([str(a.ffmpeg.resolve()), "-v", "error", "-i", str(source),
                                       "-f", "f32le", "-"], timeout=120)
        reference = array("f")
        reference.frombytes(raw)
        worker = Supervisor(a.worker.resolve(), runtime_env(a.runtime.resolve(), root / "registry.bin"), log)
        try:
            for ms in (125, 9000, 15000, 60000, 120000, 180000, 15000):
                started = time.monotonic()
                header, pcm = worker.finish(worker.begin(source, ms, ms + 250))
                row = {"requested_ms": ms, "wall_ms": round((time.monotonic()-started)*1000, 2),
                       "ok": header["ok"]}
                if header["ok"]:
                    actual = array("f")
                    actual.frombytes(pcm)
                    offset = round(ms * 48)
                    # Find a possible sample offset using a sparse comparison,
                    # then calculate full-window error at the best offset.
                    candidates = range(max(0, offset-1024), min(len(reference)-len(actual), offset+1024)+1)
                    best = min(candidates, key=lambda n: sum((actual[i]-reference[n+i])**2
                               for i in range(0, len(actual), 97)))
                    rms = (sum((v-reference[best+i])**2 for i, v in enumerate(actual))/len(actual))**0.5
                    row.update(start_ms=header["start_ms"], offset_samples=best-offset,
                               rms_error=rms, samples=len(actual))
                else:
                    row["error"] = header.get("error")
                results.append(row)
            worker.close(graceful=True)
        finally:
            worker.close()
    (a.output / "long-matroska.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
