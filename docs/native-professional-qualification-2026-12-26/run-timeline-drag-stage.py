"""Run the mounted timeline gesture and native scene comparison on Windows."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

here = Path(__file__).resolve().parent
root = here.parents[1]
target = Path(os.environ.get("CARGO_TARGET_DIR", r"D:\octavius-tauri-target"))
deps = target / "debug/deps"
gst = Path(os.environ["LOCALAPPDATA"]) / "Programs/gstreamer/1.0/msvc_x86_64"
skia = target / "debug/build/skia-bindings-74aea713c7d56f39/out/skia"
win = Path.home() / ".cargo/registry/src/index.crates.io-1949cf8c6b5b557f/windows_x86_64_msvc-0.52.6/lib"
native = Path(sys.argv[1]).resolve()
edge = os.environ.get("OCTAVIUS_AUDIT_EDGE", r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe")
with tempfile.TemporaryDirectory(prefix="octavius-timeline-") as directory:
    work = Path(directory)
    env = dict(os.environ, OCTAVIUS_PANEL_TIMELINE="1", OCTAVIUS_PANEL_TAURI="1",
               OCTAVIUS_AUDIT_EFFECTS="1", OCTAVIUS_AUDIT_PROJECT_PATH=str(work / "project.octavius"),
               OCTAVIUS_SCENE_PROBE=str(work / "scene.exe"))
    env["PATH"] = str(gst / "bin") + os.pathsep + env["PATH"]
    subprocess.run(["rustc", "--edition=2021", "-C", "debuginfo=0", "-L", f"dependency={deps}",
                    "-L", f"native={gst / 'lib'}", "-L", f"native={win}", "-L", f"native={skia}",
                    "--extern", f"octavius_core={deps / 'liboctavius_core-16ade6cd8771e609.rlib'}",
                    "--extern", f"octavius_playback={target / 'debug/liboctavius_playback.rlib'}",
                    "--extern", f"serde_json={deps / 'libserde_json-cb129fea70533c24.rlib'}",
                    str(here / "verify-timeline-drag-scene.rs"), "-o", str(work / "scene.exe")],
                   cwd=root, env=env, check=True)
    subprocess.run(["node", str(here / "build-panel-harness.cjs"), str(work / "bundle.js")],
                   cwd=root, env=env, check=True)
    subprocess.run(["node", str(here / "run-panel-harness.cjs"), str(native), str(work / "bundle.js"),
                    str(work), edge], cwd=root, env=env, check=True)
