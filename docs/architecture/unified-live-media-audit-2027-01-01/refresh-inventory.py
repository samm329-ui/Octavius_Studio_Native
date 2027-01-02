"""Refresh lexical source inventory and numbered evidence from the repository root."""
from pathlib import Path
import csv
import re
import subprocess

ROOT = Path(subprocess.check_output(["git", "rev-parse", "--show-toplevel"], text=True).strip())
OUT = Path(__file__).resolve().parent
EXT = {".rs", ".toml", ".ts", ".tsx", ".js", ".json", ".ps1", ".py", ".sh", ".yml", ".yaml", ".c", ".h", ".cpp", ".cs"}
TOKEN = re.compile(r"""ffmpeg|ffprobe|libav(?:codec|format|util|filter)?|gstlibav|symphonia|gstreamer|wasapi|cpal|audiocontext|decodeaudiodata|htmlvideoelement|webcodecs|videodecoder|audiodecoder|createElement\s*\(\s*["'](?:video|audio|canvas)["']""", re.I)

def category(path):
    if "/tests/" in path or path.endswith(("_tests.rs", ".test.ts", ".test.tsx")):
        return "test-or-fixture"
    if path.startswith("rust/vendor/"):
        return "vendored"
    if path.startswith("packaging/") or path.endswith(("Cargo.toml", "tauri.conf.json")):
        return "dependency-or-packaging"
    if path.startswith("apps/editor-ui/"):
        return "frontend-review"
    if "/audio_session.rs" in path or "/device_clock.rs" in path:
        return "live-audio"
    if "/gstreamer_" in path or "/media_providers/" in path:
        return "live-video-or-runtime"
    if path.startswith("rust/export/"):
        return "shared-or-export-review"
    if path.startswith("apps/desktop/"):
        return "shell-or-job-review"
    return "other-review"

def inventory():
    raw = subprocess.check_output(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"])
    paths = sorted(set(raw.decode("utf-8").split("\0")))
    count = 0
    with (OUT / "dependency-inventory.tsv").open("w", encoding="utf-8", newline="") as target:
        writer = csv.writer(target, delimiter="\t", lineterminator="\n")
        writer.writerow(["path", "line", "category", "tokens"])
        for path in paths:
            if not path or path.startswith(("docs/", "rust/vendor/", "node_modules/")):
                continue
            file = ROOT / path
            if file.suffix.lower() not in EXT or not file.is_file():
                continue
            for number, line in enumerate(file.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
                tokens = sorted({m.group().lower() for m in TOKEN.finditer(line)})
                if tokens:
                    writer.writerow([path, number, category(path), ",".join(tokens)])
                    count += 1
    print(f"{count} matching source lines")

if __name__ == "__main__":
    inventory()
