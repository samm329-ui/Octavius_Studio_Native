"""Trace tagged 10-bit PQ and HLG neutral patches into native FP16.

Usage: python verify-hdr-transfer.py <native-dump-exe> <ffmpeg> <ffprobe>
"""
import json
import math
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

probe, ffmpeg, ffprobe = (str(Path(x).resolve()) for x in sys.argv[1:])
codes = [64, 128, 256, 400, 512, 600, 720, 850, 940]
w, h = 1152, 32
patch_width = w // len(codes)

def linear(v, transfer):
    if transfer == 'smpte2084':
        p = max(v, 0) ** (1 / (2523 / 32))
        return (max(p - 3424 / 4096, 0) / (2413 / 128 - 2392 / 128 * p)) ** (1 / (2610 / 16384)) * 100
    a, b, c = 0.17883277, 0.28466892, 0.55991073
    return v*v/3 if v <= 0.5 else (math.exp((v-c)/a)+b)/12

with tempfile.TemporaryDirectory(prefix='octavius-hdr-') as tmp:
    root = Path(tmp)
    y = b''.join(struct.pack('<H', codes[x // patch_width]) for _ in range(h) for x in range(w))
    uv = struct.pack('<H', 512) * (w*h)
    raw = y + uv + uv
    (root/'source.yuv').write_bytes(raw * 12)
    for transfer in ('smpte2084', 'arib-std-b67'):
        media = root / f'{transfer}.mkv'
        subprocess.run([ffmpeg, '-v','error','-y','-f','rawvideo','-pixel_format','yuv444p10le',
            '-video_size',f'{w}x{h}','-framerate','30','-i',str(root/'source.yuv'),
            '-vf',f'setparams=color_primaries=bt2020:color_trc={transfer}:colorspace=bt2020nc:range=limited',
            '-c:v','ffv1','-pix_fmt','yuv444p10le','-color_range','tv','-colorspace','bt2020nc',
            '-color_primaries','bt2020','-color_trc',transfer,str(media)], check=True, timeout=30)
        metadata = subprocess.check_output([ffprobe,'-v','error','-show_entries',
            'stream=pix_fmt,color_range,color_space,color_transfer,color_primaries','-of','json',str(media)])
        tags = json.loads(metadata)['streams'][0]
        print(transfer, tags, flush=True)
        assert tags.get('color_transfer') == transfer and tags.get('color_primaries') == 'bt2020', tags
        decoded = subprocess.check_output([ffmpeg,'-v','error','-i',str(media),'-frames:v','1',
            '-f','rawvideo','-pix_fmt','yuv444p10le','-'])
        assert decoded == raw
        canonical, working = root/'canonical.rgba', root/'working.rgba16f'
        result = subprocess.run([probe,str(media),str(canonical),str(working)],check=True,capture_output=True,text=True,timeout=60)
        print(result.stdout, flush=True)
        cbuf, wbuf = canonical.read_bytes(), working.read_bytes()
        assert len(cbuf) == len(wbuf) == w*h*8
        for i, code in enumerate(codes):
            offset = (16*w+i*patch_width+patch_width//2)*8
            encoded = struct.unpack_from('<4H', cbuf, offset)
            actual = struct.unpack_from('<4e', wbuf, offset)
            ideal = linear((code-64)/876, transfer)
            from_canonical = linear(encoded[0]/65535, transfer)
            signal = (code-64)/876
            hdr_reference = ideal * 100 / 203 if transfer == 'smpte2084' else ideal**1.2 * 1000 / 203
            print(f'code={code} canonical={encoded} working={actual} ideal={ideal:.8g} '
                  f'canonical_transfer={from_canonical:.8g} '
                  f'hdr_203nit_reference={hdr_reference:.8g} '
                  f'working_error={abs(actual[0]-from_canonical):.8g}', flush=True)
