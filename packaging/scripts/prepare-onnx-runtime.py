"""Provision the pinned Windows x64 ONNX Runtime and DirectML redistributables.

Archives are verified before extraction. Existing mismatched files are never
overwritten. Use --archives for an offline directory of the named NuGet files.
"""
import argparse
import hashlib
import json
from pathlib import Path
import tempfile
from urllib.request import urlretrieve
import zipfile

ROOT = Path(__file__).resolve().parents[2]
SHELL = ROOT / "apps/desktop/src-tauri"


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--archives", type=Path)
    args = parser.parse_args()
    manifest = json.loads((SHELL / "onnx-runtime-manifest.json").read_text(encoding="utf-8"))
    target = SHELL / "onnx-runtime"
    pending = []
    with tempfile.TemporaryDirectory(prefix="octavius-onnx-") as temp:
        for archive in manifest["archives"]:
            path = args.archives / archive["name"] if args.archives else Path(temp) / archive["name"]
            if not args.archives:
                urlretrieve(archive["url"], path)
            if digest(path) != archive["sha256"]:
                raise ValueError(f"Archive hash mismatch: {path}")
            with zipfile.ZipFile(path) as zipped:
                for item in archive["files"]:
                    data = zipped.read(item["source"])
                    if hashlib.sha256(data).hexdigest() != item["sha256"]:
                        raise ValueError(f"File hash mismatch: {item['source']}")
                    dest = target / item["target"]
                    if dest.exists() and digest(dest) != item["sha256"]:
                        raise ValueError(f"Refusing to replace mismatched file: {dest}")
                    pending.append((dest, data))
        for dest, data in pending:
            dest.parent.mkdir(parents=True, exist_ok=True)
            if not dest.exists():
                with dest.open("xb") as stream:
                    stream.write(data)
    print(f"Verified runtime: {target}")


if __name__ == "__main__":
    main()
