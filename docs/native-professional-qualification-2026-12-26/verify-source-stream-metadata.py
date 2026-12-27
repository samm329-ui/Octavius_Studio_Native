"""Verify source metadata through native import and project JSON reopen."""
import os
from pathlib import Path
import runpy
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
BIN = ROOT / "apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin"


def main():
    png = runpy.run_path(str(Path(__file__).with_name("verify-footage-precision.py")))["png"]
    with tempfile.TemporaryDirectory(prefix="octavius-source-metadata-") as temp:
        folder = Path(temp)
        png(folder / "rgb8.png", 8)
        png(folder / "rgb16.png", 16)
        subprocess.run([
            str(BIN / "ffmpeg.exe"), "-v", "error", "-y", "-filter_threads", "1",
            "-f", "lavfi", "-i", "testsrc2=size=128x72:rate=24:duration=0.5",
            "-c:v", "ffv1", "-pix_fmt", "yuv444p10le", "-color_range", "tv",
            "-colorspace", "bt709", "-color_trc", "bt709", "-color_primaries", "bt709",
            str(folder / "tagged.mkv"),
        ], check=True)
        env = dict(os.environ, OCTAVIUS_METADATA_FIXTURES=str(folder),
                   OCTAVIUS_FFPROBE=str(BIN / "ffprobe.exe"))
        subprocess.run([
            "cargo", "test", "--manifest-path", "rust/engine/Cargo.toml",
            "-p", "octavius-app", "--lib", "source_stream_metadata_real_import_roundtrip",
            "--locked", "--offline", "--", "--ignored", "--nocapture",
        ], cwd=ROOT, env=env, check=True, timeout=300)


if __name__ == "__main__":
    main()
