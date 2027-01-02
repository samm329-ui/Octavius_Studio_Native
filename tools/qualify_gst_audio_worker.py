"""Test the qualification-only audio worker process boundary."""
import argparse
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import time
import wave


def main():
    p = argparse.ArgumentParser()
    for key in ("worker", "runtime", "output"):
        p.add_argument("--" + key, type=Path, required=True)
    a = p.parse_args()
    env = os.environ.copy()
    runtime = a.runtime.resolve()
    for key in list(env):
        if key.upper().startswith(("GST_", "GSTREAMER_")):
            env.pop(key)
    env.update(PATH=str(runtime / "bin") + os.pathsep + env.get("PATH", ""),
               GST_PLUGIN_PATH_1_0=str(runtime / "lib/gstreamer-1.0"),
               GST_PLUGIN_SYSTEM_PATH_1_0="",
               GST_PLUGIN_SCANNER_1_0=str(runtime / "libexec/gstreamer-1.0/gst-plugin-scanner.exe"))
    with tempfile.TemporaryDirectory(prefix="octavius-worker-probe-") as temp:
        root = Path(temp)
        env["GST_REGISTRY"] = str(root / "registry.bin")
        wav = root / "fixture.wav"
        values = [((i * 97) % 20001) - 10000 for i in range(48000)]
        with wave.open(str(wav), "wb") as f:
            f.setparams((1, 2, 48000, 0, "NONE", "not compressed"))
            f.writeframes(struct.pack("<48000h", *values))
        request = json.dumps({"path": str(wav), "start_ms": 125, "end_ms": 375}).encode()
        command = [str(a.worker.resolve())]
        # Terminate an owned worker before it receives a request. The parent
        # remains alive and starts a fresh worker for the next request.
        child = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                 stderr=subprocess.PIPE, env=env)
        child.kill()
        child.communicate(timeout=15)
        killed = child.returncode
        times = []
        for _ in range(3):
            start = time.monotonic()
            result = subprocess.run(command, input=request, capture_output=True, env=env,
                                    timeout=30, check=True)
            times.append(round((time.monotonic() - start) * 1000, 2))
            length = struct.unpack_from("<I", result.stdout)[0]
            header = json.loads(result.stdout[4:4 + length])
            raw = result.stdout[4 + length:]
            assert header["sample_rate"] == 48000 and header["channels"] == 1
            assert header["samples"] == 12000 and len(raw) == 48000
            actual = struct.unpack("<12000f", raw)
            assert all(abs(v - values[i + 6000] / 32768) < 1e-6 for i, v in enumerate(actual))
        invalid = subprocess.run(command, input=b'{}', capture_output=True, env=env, timeout=15)
        assert invalid.returncode != 0
    a.output.write_text(json.dumps({"terminated_worker_exit": killed, "restarted_requests": 3,
        "request_wall_ms": times, "invalid_request_exit": invalid.returncode,
        "scope": "Controlled process termination and PCM parity; no native crash or GPU isolation test."},
        indent=2), encoding="utf-8")


if __name__ == "__main__":
    main()
