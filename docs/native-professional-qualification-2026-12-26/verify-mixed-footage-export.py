"""Compare a mixed-source native export with decoded source frames.

Usage: python verify-mixed-footage-export.py <native-exe> <ffmpeg> <ffprobe> [mixed|videos|all]
Run with the GStreamer SDK bin directory on PATH on Windows.
"""
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import zlib
import numpy as np

native, ffmpeg, ffprobe = (str(Path(x).resolve()) for x in sys.argv[1:4])
mode=sys.argv[4] if len(sys.argv)>4 else 'all'
def run(args):
    return subprocess.run(args, check=True, capture_output=True, timeout=120).stdout
def png_chunk(kind, data):
    return struct.pack('>I',len(data))+kind+data+struct.pack('>I',zlib.crc32(kind+data)&0xffffffff)
def rgb_frame(path):
    data=run([ffmpeg,'-v','error','-i',str(path),'-frames:v','1','-f','rawvideo','-pix_fmt','rgb24','-'])
    return np.frombuffer(data,dtype=np.uint8).reshape(64,320,3).astype(float)

with tempfile.TemporaryDirectory(prefix='octavius-mixed-footage-') as tmp:
    root=Path(tmp); w,h=320,64
    # Distinct patterns make a stale or wrong clip apparent at each boundary.
    rgb8=bytes(v for y in range(h) for x in range(w) for v in (x*255//(w-1), y*255//(h-1), 32))
    (root/'input.rgb').write_bytes(rgb8*6)
    run([ffmpeg,'-v','error','-f','rawvideo','-pixel_format','rgb24','-video_size',f'{w}x{h}',
         '-framerate','30','-i',str(root/'input.rgb'),'-c:v','libx264','-qp','0','-pix_fmt','yuv420p',str(root/'source8.mp4')])
    y=b''.join(struct.pack('<H',64+round(x*876/(w-1))) for _ in range(h) for x in range(w))
    u=struct.pack('<H',570)*(w*h); v=struct.pack('<H',460)*(w*h)
    (root/'input.yuv').write_bytes((y+u+v)*6)
    run([ffmpeg,'-v','error','-f','rawvideo','-pixel_format','yuv444p10le','-video_size',f'{w}x{h}',
         '-framerate','30','-i',str(root/'input.yuv'),'-vf',
         'setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=limited',
         '-c:v','ffv1',str(root/'source10.mkv')])
    rows=b''.join(b'\0'+b''.join(struct.pack('>HHH',round(x*65535/(w-1)),round(yy*65535/(h-1)),16384) for x in range(w)) for yy in range(h))
    (root/'rgb16.png').write_bytes(b'\x89PNG\r\n\x1a\n'+png_chunk(b'IHDR',struct.pack('>IIBBBBB',w,h,16,2,0,0,0))+
        png_chunk(b'IDAT',zlib.compress(rows))+png_chunk(b'IEND',b''))
    sources=[root/'source8.mp4',root/'source10.mkv',root/'rgb16.png']
    references=[rgb_frame(p) for p in sources]
    for source in sources:
        meta=json.loads(run([ffprobe,'-v','error','-select_streams','v:0','-show_entries',
            'stream=codec_name,pix_fmt,width,height,color_space,color_transfer,color_primaries','-of','json',str(source)]))
        print('source',source.name,meta['streams'][0],flush=True)
    for current in [m for m in ('mixed','videos') if mode in ('all',m)]:
      for profile,filename in [('rgba8','Rgba8Fast.mp4'),('fp16','Rgba16FloatQuality.mp4')]:
        result=subprocess.run([native,str(root),profile,current],capture_output=True,text=True,timeout=120)
        print('native',profile,'exit',result.returncode,result.stdout[-2000:],result.stderr[-1000:],flush=True)
        output=root/(current+'-'+filename)
        if result.returncode or not output.exists():
            print(current,profile,'no completed output',flush=True); continue
        meta=json.loads(run([ffprobe,'-v','error','-select_streams','v:0','-show_entries',
            'stream=codec_name,pix_fmt,nb_frames,width,height','-of','json',str(output)]))['streams'][0]
        print('output',profile,meta,flush=True)
        raw=run([ffmpeg,'-v','error','-i',str(output),'-f','rawvideo','-pix_fmt','rgb24','-'])
        frames=np.frombuffer(raw,dtype=np.uint8).reshape(-1,h,w,3).astype(float)
        print('decoded_frames',len(frames),flush=True)
        for i,reference in enumerate(references if current=='mixed' else references[:2]):
            frame=frames[i*6+2]
            print(current,profile,'source',sources[i].name,'frame',i*6+2,
                  'rgb_mae',float(np.mean(np.abs(frame-reference))),
                  'red_levels',len(np.unique(frame[:,:,0])),flush=True)
