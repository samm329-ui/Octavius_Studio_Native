"""Verify the pinned SAM bundle and generate a Tauri resource override.

Run with BUNDLE_DIRECTORY NEW_OVERRIDE_JSON. The Rust manifest is authoritative.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[2]
MANIFEST = ROOT / "rust/export/crates/mask-intel/src/manifest.rs"


def verify_mask_bundle(directory):
    directory = Path(directory).resolve(strict=True)
    source = MANIFEST.read_text(encoding="utf-8")
    section = source.split("pub fn sam2_1_tiny()", 1)[1].split("/// Offline manager", 1)[0]
    entries = re.findall(r'file_name: "([^"]+)"\.into\(\),\s*sha256_checksum: "([0-9a-f]{64})"\.into\(\),\s*size_bytes: ([\d_]+)', section)
    if len(entries) != 6:
        raise ValueError("Unexpected pinned SAM manifest structure")
    verified = []
    for name, digest, size in entries:
        path = directory / name
        if not path.is_file() or path.stat().st_size != int(size.replace("_", "")):
            raise ValueError(f"Missing or incorrect size: {name}")
        with path.open("rb") as stream:
            actual = hashlib.file_digest(stream, "sha256").hexdigest()
        if actual != digest:
            raise ValueError(f"Incorrect SHA-256: {name}")
        verified.append(path)
    return verified


def mask_bundle_resources(directory, source_root=None):
    resources = {}
    root = Path(source_root or ROOT / "apps/desktop/src-tauri").resolve()
    for path in verify_mask_bundle(directory):
        # Tauri resolves resource sources relative to the configuration directory.
        # Absolute Windows paths lose their drive prefix in its resource iterator.
        relative = Path(os.path.relpath(path, root)).as_posix()
        resources[relative] = f"models/masks/sam2.1-tiny-video-onnx/{path.name}"
    return resources


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("bundle", type=Path)
    parser.add_argument("override", type=Path)
    args = parser.parse_args()
    config = {"bundle": {"resources": mask_bundle_resources(args.bundle)}}
    with args.override.open("x", encoding="utf-8") as stream:
        json.dump(config, stream, indent=2)
        stream.write("\n")
