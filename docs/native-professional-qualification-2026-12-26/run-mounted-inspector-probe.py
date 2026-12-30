"""Repeat the mounted inspector probe using an already built audit test executable."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import math
import struct
import wave

here = Path(__file__).resolve().parent
root = here.parents[1]
native = Path(sys.argv[1]).resolve()
edge = Path(os.environ.get("OCTAVIUS_AUDIT_EDGE",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"))
gst = Path(os.environ["LOCALAPPDATA"]) / "Programs/gstreamer/1.0/msvc_x86_64/bin"
env = dict(os.environ, PATH=str(gst) + os.pathsep + os.environ["PATH"],
           OCTAVIUS_PANEL_EFFECTS="1", OCTAVIUS_AUDIT_EFFECTS="1",
           OCTAVIUS_PANEL_FACADE="1", OCTAVIUS_PANEL_TAURI="1")
with tempfile.TemporaryDirectory(prefix="octavius-inspector-audit-") as tmp:
    if "--audio" in sys.argv[2:] or "--pan" in sys.argv[2:]:
        wav = Path(tmp) / "tone.wav"
        with wave.open(str(wav), "wb") as out:
            out.setparams((2, 2, 48000, 0, "NONE", "not compressed"))
            out.writeframes(b"".join(struct.pack("<hh", *([int(8000 * math.sin(2 * math.pi * 440 * i / 48000))] * 2))
                                    for i in range(48000 * 5)))
        env["OCTAVIUS_AUDIT_VOLUME_SOURCE"] = str(wav)
    if "--pan" in sys.argv[2:]:
        env["OCTAVIUS_AUDIT_PAN"] = "1"
    bundle = Path(tmp) / "panel-bundle.js"
    subprocess.run(["node", str(here / "build-panel-harness.cjs"), str(bundle)],
                   cwd=root, env=env, check=True)
    result = subprocess.run(["node", str(here / "run-panel-harness.cjs"),
                             str(native), str(bundle), tmp, str(edge)], cwd=root, env=env)
    raise SystemExit(result.returncode)
