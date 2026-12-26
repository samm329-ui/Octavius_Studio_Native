"""Sample Windows GPU process counters while a bounded GPU test runs."""
import json
from pathlib import Path
import re
import subprocess
import sys
import time

import psutil

HERE = Path(__file__).resolve().parent
RAW = HERE / "phase56-gpu-counter-raw.jsonl"


def main() -> int:
    if len(sys.argv) < 2:
        raise SystemExit("Pass the test command after the script name")
    counter = subprocess.Popen(["pwsh", "-NoProfile", "-File", str(HERE / "gpu-counter-probe.ps1"),
                                "-OutputPath", str(RAW)])
    test = None
    pids = set()
    try:
        deadline = time.monotonic() + 25
        while not RAW.exists() or RAW.stat().st_size == 0:
            if counter.poll() is not None or time.monotonic() > deadline:
                raise RuntimeError("GPU counters did not produce a sample")
            time.sleep(0.1)
        test = subprocess.Popen(sys.argv[1:])
        while test.poll() is None:
            pids.add(test.pid)
            try:
                pids.update(child.pid for child in psutil.Process(test.pid).children(recursive=True))
            except psutil.Error:
                pass
            time.sleep(0.05)
        result = test.wait()
        if counter.wait(timeout=30) != 0:
            raise RuntimeError("GPU counter collection failed")
        peak = 0
        matched = set()
        samples = 0
        for line in RAW.read_text(encoding="utf-8-sig").splitlines():
            row = json.loads(line)
            total = 0
            for item in row["samples"]:
                match = re.search(r"pid_(\d+)_", item["instance"], re.I)
                if match and int(match.group(1)) in pids:
                    matched.add(int(match.group(1)))
                    total += item["bytes"]
            peak = max(peak, total)
            samples += 1
        print(json.dumps({"test_exit": result, "counter_samples": samples,
                          "observed_test_pids": sorted(pids), "matched_gpu_pids": sorted(matched),
                          "peak_sampled_dedicated_bytes": peak,
                          "note": "One-second samples may miss short-lived GPU allocations."}, indent=2))
        return result
    finally:
        if test is not None and test.poll() is None:
            test.terminate()
            test.wait()
        if counter.poll() is None:
            counter.terminate()
            counter.wait()


if __name__ == "__main__":
    raise SystemExit(main())
