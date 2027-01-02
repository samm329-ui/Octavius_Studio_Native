"""Create a new portable test deployment without modifying release packaging."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--exe', type=Path, required=True)
    p.add_argument('--runtime', type=Path, required=True)
    p.add_argument('--destination', type=Path, required=True)
    p.add_argument('--onnx', type=Path)
    a = p.parse_args()
    dest = a.destination.resolve()
    if dest.exists() or not a.exe.is_file() or not (a.runtime / 'bin/gstreamer-1.0-0.dll').is_file():
        p.error('destination must be new and inputs must exist')
    dest.mkdir(parents=True)
    shutil.copy2(a.exe, dest / a.exe.name)
    shutil.copytree(a.runtime, dest / 'gstreamer-runtime')
    for dll in (a.runtime / 'bin').glob('*.dll'):
        shutil.copy2(dll, dest / dll.name)
    if a.onnx:
        shutil.copytree(a.onnx, dest / 'onnx-runtime')
    with (dest / a.exe.name).open('rb') as f:
        digest = hashlib.file_digest(f, 'sha256').hexdigest()
    (dest / 'qualification-build.json').write_text(json.dumps({
        'executable': a.exe.name, 'sha256': digest, 'layout': 'portable qualification deployment'
    }, indent=2), encoding='utf-8')
    print(dest)


if __name__ == '__main__':
    main()
