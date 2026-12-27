"""Verify audio-track disable through independently decoded export."""
import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
DOCS = Path(__file__).resolve().parent
EXAMPLE = ROOT / "rust/export/crates/runtime/examples/octavius_remediation_track_probe.rs"


def main():
    created = False
    try:
        with EXAMPLE.open("x", encoding="utf-8") as stream:
            created = True
            stream.write((DOCS / "verify-track-audio-export.rs").read_text(encoding="utf-8"))
        build = subprocess.run([
            "cargo", "build", "--manifest-path", "rust/export/Cargo.toml",
            "-p", "ner-runtime", "--example", EXAMPLE.stem, "--locked", "--offline",
            "--message-format=json",
        ], cwd=ROOT, stdout=subprocess.PIPE, text=True, check=True, timeout=360)
        executable = None
        for line in build.stdout.splitlines():
            try:
                item = json.loads(line)
            except ValueError:
                continue
            if (item.get("reason") == "compiler-artifact"
                    and item.get("target", {}).get("name") == EXAMPLE.stem
                    and item.get("executable")):
                executable = item["executable"]
        if not executable:
            raise RuntimeError("Probe executable was not found")
        verifier = (DOCS / "verify-track-audio-export.py").read_text(encoding="utf-8")
        old = "assert rms<1e-6 if mode=='muted' else rms>0.01"
        if old not in verifier:
            raise RuntimeError("Historical verifier changed")
        verifier = verifier.replace(old, "assert rms<1e-6 if mode in ('muted','hidden') else rms>0.01")
        ffmpeg = ROOT / "apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin/ffmpeg.exe"
        gst = Path(os.environ["LOCALAPPDATA"]) / "Programs/gstreamer/1.0/msvc_x86_64/bin"
        env = dict(os.environ, PATH=os.pathsep.join([str(gst), str(ffmpeg.parent), os.environ["PATH"]]))
        with tempfile.TemporaryDirectory(prefix="octavius-track-check-") as temp:
            script = Path(temp) / "verify.py"
            script.write_text(verifier, encoding="utf-8")
            subprocess.run(["python", str(script), executable, str(ffmpeg),
                            str(ffmpeg.with_name("ffprobe.exe"))],
                           cwd=ROOT, env=env, check=True, timeout=210)
    finally:
        if created:
            EXAMPLE.unlink()


if __name__ == "__main__":
    main()
