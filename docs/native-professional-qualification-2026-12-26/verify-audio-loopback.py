"""Measure the production audio session at the default WASAPI loopback endpoint.

Requires soundcard, comtypes, numpy and scipy on Windows. No audio is saved.
The loopback contains all audio on the selected endpoint during the test.
"""
import json
import os
from pathlib import Path
import subprocess
import sys
import threading
import time

import numpy as np
import soundcard as sc
from scipy import signal


def main():
    root = Path(__file__).resolve().parents[2]
    env = os.environ.copy()
    env["OCTAVIUS_AUDIT_AUDIO_SIGNAL"] = "1"
    child = subprocess.Popen([sys.executable, str(Path(__file__).with_name("run-isolated-tauri-ipc.py")),
                              "--fenced", "--low-memory", "--audio-device", "--audio-probe"], cwd=root, env=env,
                             stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, bufsize=1)
    ready = threading.Event()
    lines = []

    def consume():
        for line in child.stdout:
            lines.append(line)
            print(line, end="", file=sys.stderr, flush=True)
            if "AUDIT_SIGNAL_START" in line:
                ready.set()

    reader = threading.Thread(target=consume, daemon=True)
    reader.start()
    try:
        deadline = time.monotonic() + 600
        while not ready.wait(0.2):
            if child.poll() is not None:
                reader.join(timeout=5)
                raise RuntimeError("audio session did not start: " + "".join(lines[-30:]))
            if time.monotonic() >= deadline:
                raise RuntimeError("audio session startup timed out")
        speaker = sc.default_speaker()
        microphone = sc.get_microphone(id=speaker.id, include_loopback=True)
        with microphone.recorder(samplerate=48000) as recorder:
            captured = recorder.record(numframes=48000 * 5)
        child.wait(timeout=90)
        reader.join(timeout=5)
        if child.returncode:
            raise RuntimeError("audio session test failed: " + "".join(lines[-20:]))
        mono = np.mean(captured, axis=1) if captured.ndim > 1 else captured
        measured = signal.resample_poly(mono[-48000 * 2:], 1, 4)
        t = np.arange(12000 * 12) / 12000.0
        reference = np.sin(2 * np.pi * (400 * t + 20 * t * t))
        corr = signal.correlate(reference, measured, mode="valid", method="fft")
        energy = signal.convolve(reference ** 2, np.ones(len(measured)), mode="valid", method="fft")
        normalized = corr / np.sqrt(np.maximum(energy * np.dot(measured, measured), 1e-20))
        best = float(np.max(np.abs(normalized)))
        print(json.dumps({"endpoint": speaker.name, "capture_seconds": 5,
                          "rms": float(np.sqrt(np.mean(mono ** 2))), "correlation": best,
                          "reference_offset_seconds": int(np.argmax(np.abs(normalized))) / 12000}, indent=2))
        if best < 0.65:
            raise RuntimeError("loopback signal did not match the generated reference")
    finally:
        if child.poll() is None:
            child.terminate()


if __name__ == "__main__":
    main()
