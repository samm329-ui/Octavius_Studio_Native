"""Headless GStreamer still and live canonical fetch smoke tests."""
import argparse,pathlib,struct,subprocess,tempfile
p=argparse.ArgumentParser(); p.add_argument('probe',type=pathlib.Path); p.add_argument('ffmpeg',type=pathlib.Path); a=p.parse_args()
with tempfile.TemporaryDirectory(prefix='octavius-gst-precision-') as tmp:
    d=pathlib.Path(tmp); w,h=1024,64
    y=b''.join(struct.pack('<H',round(64+x*876/(w-1))) for _ in range(h) for x in range(w)); uv=struct.pack('<H',512)*(w*h)
    (d/'input.yuv').write_bytes((y+uv+uv)*12)
    files=[]
    for frames in [3,12]:
        for stem,ext,opts in [('avc10','mkv',['-c:v','libx264','-qp','0','-pix_fmt','yuv444p10le']),('prores4444','mov',['-c:v','prores_ks','-profile:v','4','-pix_fmt','yuva444p10le'])]:
            out=d/f'{stem}-{frames}.{ext}'
            subprocess.run([str(a.ffmpeg.resolve()),'-v','error','-y','-f','rawvideo','-pixel_format','yuv444p10le','-video_size',f'{w}x{h}','-framerate','30','-i',str(d/'input.yuv'),'-frames:v',str(frames),'-threads','2',*opts,'-colorspace','bt709','-color_range','tv',str(out)],check=True,timeout=40)
            files.append(str(out))
    subprocess.run([str(a.probe.resolve()),*files],check=True,timeout=90)
