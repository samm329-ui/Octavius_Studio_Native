"""Generate exact RGBA8 PNG inputs and run the native composition probe."""
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import zlib

def chunk(kind, data):
    return struct.pack('>I',len(data))+kind+data+struct.pack('>I',zlib.crc32(kind+data)&0xffffffff)

def png(path, row):
    header=struct.pack('>IIBBBBB',100,50,8,6,0,0,0)
    path.write_bytes(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',header)+chunk(b'IDAT',zlib.compress((b'\0'+row)*50))+chunk(b'IEND',b''))

with tempfile.TemporaryDirectory(prefix='octavius-alpha-composition-') as tmp:
    d=Path(tmp)
    png(d/'blue.png',bytes([0,0,255,255])*100)
    png(d/'red-alpha.png',b''.join(bytes([255,0,0,a])*20 for a in [0,64,128,192,255]))
    subprocess.run([str(Path(sys.argv[1]).resolve()),str(d)],check=True)
