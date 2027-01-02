"""Windows-only qualification of the experimental persistent GStreamer worker."""
import argparse
import json
import mmap
import os
from pathlib import Path
import queue
import struct
import subprocess
import tempfile
import threading
import time
import uuid
import wave

CAPACITY = 32 * 1024 * 1024


class Supervisor:
    """One in-flight request. Each restart owns a fresh mapping and generation."""
    def __init__(self, executable, env, log):
        self.executable, self.env, self.log = executable, env, log
        self.generation = self.serial = 0
        self.last_natural_exit = None
        self.process = self.mapping = self.pending = None
        self.start()

    def start(self):
        self.generation += 1
        self.pending = None
        self.name = "Local\\OctaviusGst-" + uuid.uuid4().hex
        self.mapping = mmap.mmap(-1, CAPACITY, tagname=self.name)
        self.responses = queue.Queue()
        self.process = subprocess.Popen([str(self.executable), "--serve"], stdin=subprocess.PIPE,
                                        stdout=subprocess.PIPE, stderr=self.log, env=self.env)
        process, responses = self.process, self.responses

        def read():
            try:
                for line in process.stdout:
                    responses.put(json.loads(line))
            except (ValueError, OSError) as error:
                responses.put(error)
            finally:
                responses.put(EOFError("worker closed its output"))

        self.reader = threading.Thread(target=read, daemon=True)
        self.reader.start()

    def close(self, graceful=False):
        if self.process:
            self.last_natural_exit = self.process.poll()
            if graceful:
                self.process.stdin.close()
                try:
                    self.process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    self.process.kill()
            elif self.process.poll() is None:
                self.process.kill()
            self.process.wait(timeout=10)
            self.reader.join(timeout=5)
            self.process.stdout.close()
            if not self.process.stdin.closed:
                self.process.stdin.close()
            self.process = None
        if self.mapping:
            self.mapping.close()
            self.mapping = None

    def receive(self, serial, stage, timeout):
        message = self.responses.get(timeout=timeout)
        if isinstance(message, Exception):
            raise message
        if message.get("id") != serial or message.get("generation") != self.generation:
            raise RuntimeError("stale or unexpected response")
        if stage == "started" and message.get("stage") != stage:
            raise RuntimeError("missing start acknowledgement")
        if stage == "done" and "ok" not in message:
            raise RuntimeError("missing completion")
        return message

    def begin(self, path, start=125, end=375, capacity=CAPACITY, delay=0):
        if self.pending is not None:
            raise RuntimeError("only one request may be in flight")
        self.serial += 1
        self.pending = self.serial
        request = dict(id=self.serial, generation=self.generation, mapping=self.name,
                       capacity=capacity, path=str(path), start_ms=start, end_ms=end)
        if delay:
            request["qualification_delay_ms"] = delay
        self.process.stdin.write(json.dumps(request).encode() + b"\n")
        self.process.stdin.flush()
        self.receive(self.serial, "started", 20)
        return self.serial

    def finish(self, serial, timeout=30):
        if self.pending != serial:
            raise RuntimeError("request is no longer current")
        message = self.receive(serial, "done", timeout)
        self.pending = None
        if not message["ok"]:
            return message, b""
        size = message["bytes"]
        if not 0 <= size <= CAPACITY or size != 4 * message["samples"]:
            raise RuntimeError("invalid PCM length")
        return message, self.mapping[:size]

    def restart(self):
        self.close()
        self.start()

    def request(self, path, start=125, end=375, timeout=30):
        # One retry after a transport/process failure. Decode errors are
        # returned to the caller and are never retried automatically.
        for attempt in range(2):
            try:
                return self.finish(self.begin(path, start, end), timeout)
            except (queue.Empty, EOFError, OSError, RuntimeError):
                if attempt:
                    try:
                        self.process.wait(timeout=0.2)
                    except subprocess.TimeoutExpired:
                        pass
                    self.close()
                    raise
                self.restart()


def runtime_env(runtime, registry):
    env = os.environ.copy()
    for key in list(env):
        if key.upper().startswith(("GST_", "GSTREAMER_")):
            env.pop(key)
    env.update(PATH=str(runtime / "bin") + os.pathsep + env.get("PATH", ""),
               GST_PLUGIN_PATH_1_0=str(runtime / "lib/gstreamer-1.0"),
               GST_PLUGIN_SYSTEM_PATH_1_0="",
               GST_PLUGIN_SCANNER_1_0=str(runtime / "libexec/gstreamer-1.0/gst-plugin-scanner.exe"),
               GST_REGISTRY=str(registry))
    return env


def main():
    p = argparse.ArgumentParser()
    for name in ("worker", "runtime", "output"):
        p.add_argument("--" + name, required=True, type=Path)
    a = p.parse_args()
    if os.name != "nt":
        p.error("Windows named mappings required")
    a.output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="octavius-persistent-") as tmp, \
            (a.output / "persistent-worker-stderr.log").open("wb") as log:
        root = Path(tmp)
        path = root / "fixture.wav"
        values = [((i * 97) % 20001) - 10000 for i in range(48000)]
        with wave.open(str(path), "wb") as f:
            f.setparams((1, 2, 48000, 0, "NONE", "not compressed"))
            f.writeframes(struct.pack("<48000h", *values))
        supervisor = Supervisor(a.worker.resolve(), runtime_env(a.runtime.resolve(), root / "registry.bin"), log)
        timings, failures = [], []
        try:
            for _ in range(3):
                t = time.monotonic()
                header, pcm = supervisor.finish(supervisor.begin(path))
                timings.append(round((time.monotonic() - t) * 1000, 2))
                assert header["ok"] and header["channels"] == 1 and header["sample_rate"] == 48000
                actual = struct.unpack("<12000f", pcm)
                assert all(abs(v - values[i + 6000] / 32768) < 1e-6 for i, v in enumerate(actual))
            header, pcm = supervisor.finish(supervisor.begin(path, capacity=4))
            assert not header["ok"] and not pcm
            for mode in ("cancel", "timeout", "terminate"):
                serial = supervisor.begin(path, delay=1500)
                t = time.monotonic()
                if mode == "timeout":
                    try:
                        supervisor.finish(serial, timeout=0.05)
                        raise AssertionError("expected timeout")
                    except queue.Empty:
                        pass
                if mode == "terminate":
                    supervisor.process.kill()
                    try:
                        supervisor.finish(serial, timeout=5)
                        raise AssertionError("expected worker exit")
                    except EOFError:
                        pass
                supervisor.restart()
                header, pcm = supervisor.request(path)
                assert header["ok"] and len(pcm) == 48000
                failures.append({"mode": mode, "generation": supervisor.generation,
                                 "restart_and_request_ms": round((time.monotonic() - t) * 1000, 2)})
            supervisor.close(graceful=True)
        finally:
            supervisor.close()
    (a.output / "persistent-worker.json").write_text(json.dumps({
        "request_ms": timings, "controlled_recovery": failures,
        "scope": "Controlled termination and timeout during a qualification delay; not a native decoder or GPU crash."
    }, indent=2), encoding="utf-8")


if __name__ == "__main__":
    main()
