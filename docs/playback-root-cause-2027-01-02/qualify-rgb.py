"""Compare GStreamer RGB conversion with known RGB input. Windows SDK required."""
import json
import os
from pathlib import Path
import struct
import subprocess

root = Path(__file__).resolve().parent
work = root / 'generated-media' / 'rgb-qualification'
work.mkdir(parents=True, exist_ok=True)
sdk = Path(os.environ.get('OCTAVIUS_GST_SDK', r'C:\Users\jishu\AppData\Local\Programs\gstreamer\1.0\msvc_x86_64'))
env = dict(os.environ, PATH=str(sdk / 'bin') + ';' + os.environ['PATH'],
           GST_PLUGIN_PATH=str(sdk / 'lib' / 'gstreamer-1.0'))
results = []
for depth in (8, 16):
    samples = (21, 93, 201) if depth == 8 else (5501, 23519, 51603)
    fmt = 'rgb24' if depth == 8 else 'rgb48le'
    encoded_fmt = 'bgr0' if depth == 8 else 'gbrp16le'
    raw, media = work / f'in{depth}.raw', work / f'rgb{depth}.mkv'
    raw.write_bytes((bytes(samples) if depth == 8 else struct.pack('<HHH', *samples)) * (64 * 64 * 2))
    subprocess.run(['ffmpeg', '-hide_banner', '-loglevel', 'error', '-y', '-f', 'rawvideo',
        '-pixel_format', fmt, '-video_size', '64x64', '-framerate', '24', '-i', str(raw),
        '-c:v', 'ffv1', '-pix_fmt', encoded_fmt, str(media)], check=True, timeout=20)
    for bits in (8, 16):
        out = work / f'out{depth}-{bits}.raw'
        fmt_out = 'RGBA' if bits == 8 else 'RGBA64_LE'
        cmd = [str(sdk / 'bin' / 'gst-launch-1.0.exe'), '-q', 'filesrc', f'location={media.as_posix()}', '!',
               'decodebin', '!', 'videoconvert', '!', f'video/x-raw,format={fmt_out}', '!',
               'filesink', f'location={out.as_posix()}']
        try:
            proc = subprocess.run(cmd, env=env, capture_output=True, timeout=25)
            data = out.read_bytes() if out.exists() else b''
            pixel = list(data[:4]) if bits == 8 else list(struct.unpack('<HHHH', data[:8])) if len(data)>=8 else []
            expected = [round(v * (255 if bits == 8 else 65535) / (255 if depth == 8 else 65535)) for v in samples]
            results.append(dict(source_bits=depth, output_bits=bits, exit=proc.returncode,
                pixel=pixel, expected_rgb=expected, max_rgb_error=max((abs(a-b) for a,b in zip(pixel,expected)),default=None),
                stderr=proc.stderr.decode(errors='replace')[-1200:]))
        except subprocess.TimeoutExpired:
            results.append(dict(source_bits=depth,output_bits=bits,error='timeout'))
(root / 'rgb-qualification.json').write_text(json.dumps(results,indent=2),encoding='utf8')
print(json.dumps(results,indent=2))
