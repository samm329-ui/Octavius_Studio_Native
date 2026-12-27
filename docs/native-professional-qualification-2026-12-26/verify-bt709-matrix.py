"""Compare native canonical pixels against an independent BT.709 matrix calculation."""
import argparse
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile

p = argparse.ArgumentParser()
for name in ('probe', 'ffmpeg', 'ffprobe'):
    p.add_argument(name, type=Path)
p.add_argument('--gstreamer-probe', type=Path)
a = p.parse_args()
probe, ffmpeg, ffprobe = (str(x.resolve()) for x in (a.probe, a.ffmpeg, a.ffprobe))
env = dict(os.environ, PATH=str(Path(ffmpeg).parent) + os.pathsep + os.environ['PATH'])
patches = [(400, 400, 700), (600, 680, 400), (200, 750, 500), (700, 450, 550),
           (64, 512, 512), (940, 512, 512)]
w, h = 1024, 32
patch_width = w // 8
with tempfile.TemporaryDirectory(prefix='octavius-bt709-') as tmp:
    root = Path(tmp)
    raw = b''.join(struct.pack('<H', patches[min(x // patch_width, len(patches)-1)][plane])
                   for plane in range(3) for _ in range(h) for x in range(w))
    (root / 'input.yuv').write_bytes(raw * 12)
    subprocess.run([ffmpeg,'-v','error','-y','-f','rawvideo','-pixel_format','yuv444p10le',
        '-video_size',f'{w}x{h}','-framerate','30','-color_range','tv','-colorspace','bt709',
        '-color_trc','bt709','-color_primaries','bt709','-i',str(root/'input.yuv'),'-frames:v','12',
        '-c:v','ffv1','-pix_fmt','yuv444p10le','-color_range','tv','-colorspace','bt709','-color_trc','bt709',
        '-color_primaries','bt709',str(root/'source.mkv')],check=True,timeout=30,env=env)
    decoded = subprocess.run([ffmpeg,'-v','error','-i',str(root/'source.mkv'),'-frames:v','1',
        '-f','rawvideo','-pix_fmt','yuv444p10le','-'],check=True,capture_output=True,timeout=30,env=env).stdout
    assert decoded == raw, f'lossless fixture changed before native decode, lengths {len(decoded)} and {len(raw)}'
    metadata = subprocess.run([ffprobe,'-v','error','-show_entries',
        'stream=pix_fmt,color_range,color_space,color_transfer,color_primaries','-of','json',
        str(root/'source.mkv')],check=True,capture_output=True,text=True,timeout=15,env=env)
    print('source',json.loads(metadata.stdout)['streams'][0],flush=True)
    result = subprocess.run([probe,str(root/'source.mkv'),str(root/'canonical.rgba'),str(root/'working.rgba16f')],
        check=True,capture_output=True,text=True,timeout=60,env=env)
    print(result.stdout,flush=True)
    data = (root/'canonical.rgba').read_bytes()
    assert len(data) == w*h*8
    direct = subprocess.run([ffmpeg,'-v','error','-ss','0.000000','-i',str(root/'source.mkv'),
        '-frames:v','1','-f','rawvideo','-pix_fmt','rgba64le','-'],check=True,
        capture_output=True,timeout=30,env=env).stdout
    print('native_equals_direct_ffmpeg', data == direct, flush=True)
    assert data == direct, 'native canonical bytes differ from direct FFmpeg conversion'
    white = struct.unpack_from('<4H', data, (16*w+5*patch_width+64)*8)[0]
    working = (root/'working.rgba16f').read_bytes()
    print('working_white_linear',struct.unpack_from('<4e',working,(16*w+5*patch_width+64)*8),flush=True)
    for filter_name, vf in [
        ('explicit_scale', 'scale=in_range=tv:out_range=pc:in_color_matrix=bt709,format=rgba64le'),
        ('accurate_round', 'scale=in_range=tv:out_range=pc:in_color_matrix=bt709:flags=accurate_rnd+full_chroma_int,format=rgba64le'),
    ]:
        variant = subprocess.run([ffmpeg,'-v','error','-i',str(root/'source.mkv'),'-frames:v','1',
            '-vf',vf,'-f','rawvideo','-pix_fmt','rgba64le','-'],check=True,
            capture_output=True,timeout=30,env=env).stdout
        print(filter_name, 'white', struct.unpack_from('<4H', variant, (16*w+5*patch_width+64)*8),
              'equals_native', variant == data, flush=True)
    expected_patches = []
    for i,(yc,uc,vc) in enumerate(patches):
        y, cb, cr = (yc-64)/876, (uc-512)/896, (vc-512)/896
        r, b = y + 1.5748*cr, y + 1.8556*cb
        g = (y - 0.2126*r - 0.0722*b)/0.7152
        expected = [max(0,min(65535,round(v*65535))) for v in (r,g,b)]
        expected_patches.append(expected)
        actual = list(struct.unpack_from('<4H',data,(16*w+i*patch_width+64)*8))
        print('patch',i,'expected',expected,'actual',actual,'max_error',
              max(abs(a-b) for a,b in zip(expected,actual)), 'white_normalized_error',
              max(abs(e-round(v*65535/white)) for e,v in zip(expected,actual)),flush=True)
    if a.gstreamer_probe:
        gst = subprocess.run([str(a.gstreamer_probe.resolve()),str(root/'source.mkv'),
            str(root/'gst-still.rgba'),str(root/'gst-live.rgba')],capture_output=True,
            text=True,timeout=40,env=env)
        print('gstreamer_exit',gst.returncode,gst.stdout,gst.stderr,flush=True)
        if gst.returncode == 0:
            still = (root/'gst-still.rgba').read_bytes()
            live = (root/'gst-live.rgba').read_bytes()
            print('gst_still_equals_live',still == live,flush=True)
            for name in ('gst-still.rgba','gst-live.rgba'):
                buf = (root/name).read_bytes()
                if len(buf) != len(data):
                    print(name,'different payload size',len(buf),len(data),flush=True)
                    continue
                for i in range(len(patches)):
                    off = (16*w+i*patch_width+64)*8
                    actual = struct.unpack_from('<4H',buf,off)
                    reference = struct.unpack_from('<4H',data,off)
                    print(name,'patch',i,'actual',actual,'max_vs_ffmpeg',
                          max(abs(x-y) for x,y in zip(actual,reference)), 'max_vs_matrix',
                          max(abs(x-y) for x,y in zip(actual,expected_patches[i])),flush=True)
                print(name,'full_frame_max_vs_ffmpeg',max(abs(a-b) for a,b in zip(
                    struct.unpack('<'+'H'*(len(buf)//2),buf),
                    struct.unpack('<'+'H'*(len(data)//2),data))),flush=True)
