import shutil
import subprocess
import sys
import tempfile
import wave
from pathlib import Path

with tempfile.TemporaryDirectory(prefix='octavius-classify-') as tmp:
    root = Path(tmp)
    with wave.open(str(root / 'same.wav'), 'wb') as wav:
        wav.setparams((1, 2, 8000, 0, 'NONE', 'not compressed'))
        wav.writeframes(b'\x00\x00' * 80)
    for extension in ('mp4', 'bin'):
        shutil.copyfile(root / 'same.wav', root / f'same.{extension}')
    subprocess.run([sys.argv[1], str(root)], check=True)
