"""Compare a decoded export frame against matched-time linear-light references."""
import json
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np

native, ffmpeg = sys.argv[1:3]
rgb_source = '--rgb' in sys.argv[3:]
single = '--single' in sys.argv[3:]
mixed = '--mixed' in sys.argv[3:]
ten_bit = '--ten-bit' in sys.argv[3:]
decode_only = '--decode-only' in sys.argv[3:]


def run(args, data=None):
    result = subprocess.run(args, input=data, capture_output=True, timeout=180)
    if result.returncode:
        raise RuntimeError(f'{args[0]} exited {result.returncode}\n'
                           f'{result.stdout.decode(errors="replace")}\n{result.stderr.decode(errors="replace")}')
    return result.stdout


def decode(path, frame=0):
    data = run([ffmpeg, '-v', 'error', '-i', str(path), '-vf', f'select=eq(n\\,{frame}),scale=64:36',
                '-frames:v', '1', '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-'])
    return np.frombuffer(data, np.uint8).reshape(36, 64, 3)


def linear(x):
    x = np.asarray(x, dtype=float) / 255
    return np.where(x <= .04045, x / 12.92, ((x + .055) / 1.055) ** 2.4)


def encode(x):
    x = np.clip(x, 0, 1)
    return np.rint(255 * np.where(x <= .0031308, 12.92 * x, 1.055 * x ** (1 / 2.4) - .055))


with tempfile.TemporaryDirectory(prefix='octavius-dissolve-export-') as tmp:
    root = Path(tmp)
    for name, rgb in [('a', (255, 0, 0)), ('b', (0, 0, 255))]:
        raw = bytes(rgb) * (64 * 36 * 24 * 5)
        format_args = (['-c:v', 'ffv1', '-pix_fmt', 'bgr0'] if rgb_source else
                       ['-vf', 'scale=out_color_matrix=bt709:out_range=tv,format=yuv444p',
                        '-c:v', 'ffv1', '-colorspace', 'bt709', '-color_primaries', 'bt709',
                        '-color_trc', 'bt709', '-color_range', 'tv'])
        size = '64x36'
        if ten_bit:
            format_args = ['-vf', 'scale=out_color_matrix=bt709:out_range=tv,format=yuv444p10le',
                           '-c:v', 'ffv1', '-colorspace', 'bt709', '-color_primaries', 'bt709',
                           '-color_trc', 'bt709', '-color_range', 'tv']
        if mixed:
            assert not rgb_source
            if name == 'a':
                format_args = ['-vf', 'scale=out_color_matrix=bt709:out_range=tv,format=yuv444p10le',
                               '-c:v', 'ffv1', '-colorspace', 'bt709', '-color_primaries', 'bt709',
                               '-color_trc', 'bt709', '-color_range', 'tv']
            else:
                size = '128x72'
                raw = bytes(rgb) * (128 * 72 * 24 * 5)
                if decode_only:
                    raw = b''.join(bytes((2 * i, 0, 255)) * (128 * 72) for i in range(120))
                format_args = ['-vf', 'scale=out_color_matrix=bt709:out_range=tv,format=yuv422p10le',
                               '-c:v', 'prores_ks', '-profile:v', '3', '-colorspace', 'bt709',
                               '-color_primaries', 'bt709', '-color_trc', 'bt709', '-color_range', 'tv']
        run([ffmpeg, '-v', 'error', '-f', 'rawvideo', '-pixel_format', 'rgb24',
             '-video_size', size, '-framerate', '24', '-i', '-', *format_args,
             str(root / f'{name}.mkv')], raw)
        if mixed:
            metadata = subprocess.run([ffmpeg, '-hide_banner', '-i', str(root / f'{name}.mkv')],
                                      capture_output=True, text=True, timeout=30).stderr
            print('source_metadata', name, next(line.strip() for line in metadata.splitlines()
                                                 if 'Video:' in line), flush=True)
    if decode_only:
        print(run([native, str(root)]).decode(errors='replace'), flush=True)
        sys.exit(0)
    if rgb_source:
        result = subprocess.run([native, str(root)], capture_output=True, text=True, timeout=180)
        print('rgb_ffv1_exit', result.returncode, result.stdout, result.stderr, flush=True)
        assert result.returncode != 0 and 'unsupported source matrix tag: gbr' in result.stdout
        sys.exit(0)
    print(run([native, str(root)]).decode(errors='replace'), flush=True)
    if single:
        graph = json.loads((root / 'graph.json').read_text(encoding='utf-8'))
        print('graph_node_types', [next(iter(node)) for node in graph['nodes']], flush=True)
        for node in graph['nodes']:
            if 'Composite' in node or 'Transition' in node:
                print('graph_composition_node', node, flush=True)
    a, b = (decode(root / f'{name}.mkv')[18, 32] for name in ('a', 'b'))
    actual = decode(root / 'output.mp4', 0 if single else 45)[18, 32]
    p = .25  # frame 45 = 1875 ms, centered 500 ms transition at 2000 ms
    expected = encode(linear(a) * (1 - p) + linear(b) * p)
    layered = encode(linear(a) * (1 - p) ** 2 + linear(b) * p)
    print('source_a', a.tolist(), 'source_b', b.tolist(), 'frame', 45, 'time_ms', 1875)
    print('linear_reference', expected.tolist(), 'layered_reference', layered.tolist(), 'decoded_export', actual.tolist())
    correct_error = float(np.max(np.abs(actual.astype(float) - expected)))
    layered_error = float(np.max(np.abs(actual.astype(float) - layered)))
    print('max_channel_error_linear', correct_error, 'max_channel_error_layered', layered_error)
    assert min(correct_error, layered_error) <= 8, 'export matches neither reference within codec tolerance'
