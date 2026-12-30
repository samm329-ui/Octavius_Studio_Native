"""Run the native relink probe in a disposable project directory."""
import argparse
from pathlib import Path
import subprocess
import tempfile

p = argparse.ArgumentParser()
p.add_argument('probe', type=Path)
args = p.parse_args()
with tempfile.TemporaryDirectory(prefix='octavius-relink-roundtrip-') as tmp:
    subprocess.run([str(args.probe.resolve()), str(Path(tmp) / 'project.octavius')],
                   check=True, timeout=30)
