"""Compare native AAC full/ranged PCM with an independent FFmpeg decode."""
import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
DOCS = Path(__file__).resolve().parent
EXAMPLE = ROOT / "rust/export/crates/runtime/examples/octavius_remediation_aac_probe.rs"


def main():
    ffmpeg = ROOT / "apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin/ffmpeg.exe"
    env = dict(os.environ, PATH=os.pathsep.join([str(ffmpeg.parent), os.environ["PATH"]]))
    created = False
    try:
        with EXAMPLE.open("x", encoding="utf-8") as stream:
            created = True
            stream.write((DOCS / "verify-aac-origin.rs").read_text(encoding="utf-8"))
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
        with tempfile.TemporaryDirectory(prefix="octavius-aac-origin-") as temp:
            root = Path(temp)
            subprocess.run([
                str(ffmpeg), "-v", "error", "-f", "lavfi", "-i",
                "anoisesrc=color=white:seed=42:sample_rate=44100:duration=0.5",
                "-f", "lavfi", "-i",
                "anoisesrc=color=white:seed=73:sample_rate=48000:duration=0.5",
                "-map", "0:a", "-map", "1:a", "-c:a", "aac", str(root / "streams.m4a"),
            ], check=True, env=env, timeout=30)
            for index in range(2):
                subprocess.run([
                    str(ffmpeg), "-v", "error", "-i", str(root / "streams.m4a"),
                    "-map", f"0:a:{index}", "-af",
                    "aresample=async=1:min_hard_comp=0.000001:first_pts=0",
                    "-f", "f32le", "-acodec", "pcm_f32le", str(root / f"reference-{index}.f32"),
                ], check=True, env=env, timeout=30)
            subprocess.run([executable, str(root)], check=True, env=env, timeout=180)
    finally:
        if created:
            EXAMPLE.unlink()


if __name__ == "__main__":
    main()
