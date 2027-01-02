"""Compare AAC presentation-time windows to timestamp-aware local references."""
import argparse
from array import array
import json
import math
from pathlib import Path
import queue
import subprocess
import tempfile

from qualify_persistent_gst_worker import Supervisor, runtime_env


def run(command):
    return subprocess.check_output([str(x) for x in command], stderr=subprocess.PIPE)


def compare(actual, reference, target, rate):
    if not actual or target + len(actual) > len(reference):
        return {"comparison": "reference window unavailable"}
    def score(offset):
        return sum((actual[i] - reference[offset+i])**2 for i in range(0, len(actual), 37))
    candidates = range(max(0, target-2048), min(len(reference)-len(actual), target+2048)+1)
    best = min(candidates, key=score)
    def correlation(offset):
        a = sum(v*v for v in actual)
        b = sum(reference[offset+i]**2 for i in range(len(actual)))
        dot = sum(v*reference[offset+i] for i, v in enumerate(actual))
        return dot / math.sqrt(a*b) if a*b else None
    return {"offset_samples": best-target, "offset_ms": (best-target)*1000/rate,
            "correlation_at_target": correlation(target), "correlation_at_best": correlation(best),
            "rms_at_target": math.sqrt(sum((v-reference[target+i])**2 for i,v in enumerate(actual))/len(actual))}


def main():
    p = argparse.ArgumentParser()
    for name in ("worker", "runtime", "ffmpeg", "ffprobe", "output"):
        p.add_argument("--" + name, required=True, type=Path)
    p.add_argument("--source-dir", type=Path)
    a = p.parse_args()
    a.output.mkdir(parents=True, exist_ok=True)
    ff, fp = a.ffmpeg.resolve(), a.ffprobe.resolve()
    results = []
    with tempfile.TemporaryDirectory(prefix="octavius-aac-delay-") as temp, \
            (a.output / "worker.log").open("wb") as log:
        root = Path(temp)
        cases = []
        for rate in (32000, 44100, 48000):
            for encoder in ("aac", "aac_mf"):
                for container in ("mka", "m4a"):
                    for gap in ((False, True) if container == "mka" else (False,)):
                        name = f"{rate}-{encoder}-{container}-{'gap' if gap else 'continuous'}"
                        path = root / (name + "." + container)
                        signal = f"aevalsrc=0.18*sin(2*PI*(211*t+1.7*t*t))+0.12*sin(2*PI*(397*t+0.9*t*t)):s={rate}:d=126"
                        cmd = [ff, "-v", "error", "-y", "-f", "lavfi", "-i", signal]
                        if gap: cmd += ["-af", "aselect='not(between(t,60,62))'"]
                        cmd += ["-c:a", encoder, "-b:a", "192k", path]
                        try:
                            run(cmd)
                            cases.append((name, path))
                        except subprocess.CalledProcessError as error:
                            results.append({"case": name, "encode_error": error.stderr.decode(errors="replace")[-1000:]})
        if a.source_dir:
            cases.extend((p.name, p.resolve()) for p in sorted(a.source_dir.iterdir())
                         if p.suffix.lower() in (".mka", ".mkv", ".m4a", ".mp4", ".aac"))
        worker = Supervisor(a.worker.resolve(), runtime_env(a.runtime.resolve(), root / "registry.bin"), log)
        try:
            for name, path in cases:
                probe = json.loads(run([fp, "-v", "error", "-select_streams", "a:0", "-show_streams",
                                        "-show_packets", "-read_intervals", "%+#2", "-of", "json", path]))
                stream = probe["streams"][0]
                rate = int(stream["sample_rate"])
                case = {"case": name, "rate": rate, "initial_padding": stream.get("initial_padding"),
                        "trailing_padding": stream.get("trailing_padding"),
                        "first_packets": probe.get("packets", []), "seeks": []}
                duration_info = json.loads(run([fp, "-v", "error", "-show_entries",
                    "format=duration", "-of", "json", path]))
                duration = float(duration_info.get("format", {}).get("duration", 0))
                if duration > 0:
                    tail = json.loads(run([fp, "-v", "error", "-select_streams", "a:0",
                        "-show_packets", "-read_intervals", f"{max(0, duration-2)}%", "-of", "json", path]))
                    case["last_packets"] = tail.get("packets", [])[-2:]
                    case["duration_seconds"] = duration
                if int(stream["channels"]) != 1:
                    case["comparison"] = "mono fixtures required for sample comparison"
                    results.append(case)
                    continue
                reference = array("f")
                reference.frombytes(run([ff, "-v", "error", "-i", path, "-af",
                    f"aresample={rate}:async=1:first_pts=0", "-ac", "1", "-f", "f32le", "-"]))
                for ms in (0, 125, 4000, 59000, 59900, 60500, 62200, 120000, 124500, 125900, 59000):
                    try:
                        header, raw = worker.request(path, ms, ms + 250)
                        row = {"requested_ms": ms, "ok": header["ok"]}
                        if header["ok"]:
                            actual = array("f")
                            actual.frombytes(raw)
                            row.update(reported_start_ms=header["start_ms"], samples=len(actual))
                            row.update(compare(actual, reference, round(ms*rate/1000), rate))
                        else:
                            row["error"] = header.get("error")
                    except (EOFError, OSError, RuntimeError, TimeoutError, queue.Empty) as error:
                        row = {"requested_ms": ms, "ok": False, "transport_error": repr(error)}
                        worker.restart()
                    case["seeks"].append(row)
                results.append(case)
            worker.close(graceful=True)
        finally:
            worker.close()
    (a.output / "aac-delay-matrix.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(f"Recorded {len(results)} AAC cases")


if __name__ == "__main__":
    main()
