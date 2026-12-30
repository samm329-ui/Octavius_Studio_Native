"""Verify PNG alpha through GPU composition and independently decoded export."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
DOCS = Path(__file__).resolve().parent
EXAMPLE = ROOT / "rust/export/crates/runtime/examples/octavius_remediation_alpha_probe.rs"


def main():
    options = sys.argv[1:]
    if any(option not in {"--qtrle", "--video", "--delivery"} for option in options):
        raise ValueError("Supported options are --qtrle, --video and --delivery")
    created = False
    try:
        # Never replace an existing example or another running probe.
        with EXAMPLE.open("x", encoding="utf-8", newline="") as stream:
            created = True
            stream.write((DOCS / "verify-alpha-export.rs").read_text(encoding="utf-8"))
        build = subprocess.run([
            "cargo", "build", "--manifest-path", "rust/export/Cargo.toml",
            "-p", "ner-runtime", "--example", EXAMPLE.stem,
            "--locked", "--offline", "--message-format=json",
        ], cwd=ROOT, stdout=subprocess.PIPE, text=True, check=True, timeout=300)
        executable = None
        for line in build.stdout.splitlines():
            try:
                artifact = json.loads(line)
            except ValueError:
                continue
            if (artifact.get("reason") == "compiler-artifact"
                    and artifact.get("target", {}).get("name") == EXAMPLE.stem
                    and artifact.get("executable")):
                executable = artifact["executable"]
        if not executable:
            raise RuntimeError("Probe executable was not found")

        # The historical verifier expects the known FP16 failure. Require
        # correct decoded output for both profiles in this qualification.
        verifier = (DOCS / "verify-alpha-export.py").read_text(encoding="utf-8")
        old = """            if (video and not qtrle) or profile=='rgba8_fast' or a==255:
                assert error<=8, (profile,a,error)
            else:
                assert error>100, (profile,a,error)"""
        if old not in verifier:
            raise RuntimeError("Historical verifier has changed")
        verifier = verifier.replace(old, "            assert error<=8, (profile,a,error)")
        ffmpeg = ROOT / "apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin/ffmpeg.exe"
        gst = Path(os.environ["LOCALAPPDATA"]) / "Programs/gstreamer/1.0/msvc_x86_64/bin"
        env = dict(os.environ, PATH=os.pathsep.join([str(gst), str(ffmpeg.parent), os.environ["PATH"]]))
        with tempfile.TemporaryDirectory(prefix="octavius-alpha-verifier-") as temp:
            script = Path(temp) / "verify.py"
            script.write_text(verifier, encoding="utf-8")
            subprocess.run(["python", str(script), executable, str(ffmpeg), *options],
                           cwd=ROOT, env=env, check=True, timeout=210)
    finally:
        if created:
            EXAMPLE.unlink()


if __name__ == "__main__":
    main()
