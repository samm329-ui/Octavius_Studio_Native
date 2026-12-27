"""Generate small codec fixtures and exercise the production decoder provider.

Requires the compiled verify-footage-precision executable. This is a decode
acceptance/precision smoke test, not a fidelity or full export qualification.
"""
import argparse, json, os, pathlib, struct, subprocess, tempfile

p=argparse.ArgumentParser(); p.add_argument('probe',type=pathlib.Path); p.add_argument('ffmpeg',type=pathlib.Path); p.add_argument('ffprobe',type=pathlib.Path); a=p.parse_args()
ff=str(a.ffmpeg.resolve()); fp=str(a.ffprobe.resolve()); probe=str(a.probe.resolve())
with tempfile.TemporaryDirectory(prefix='octavius-codec-sweep-') as tmp:
    d=pathlib.Path(tmp); w,h,n=1024,32,3
    y=b''.join(struct.pack('<H',round(64+x*876/(w-1))) for _ in range(h) for x in range(w))
    uv=struct.pack('<H',512)*(w*h)
    (d/'input.yuv').write_bytes((y+uv+uv)*n)
    specs=[
      ('avc10.mkv',['-c:v','libx264','-qp','0','-pix_fmt','yuv444p10le']),
      ('hevc10.mkv',['-c:v','libx265','-x265-params','pools=1:frame-threads=1:log-level=error:lossless=1','-pix_fmt','yuv444p10le']),
      ('prores422.mov',['-c:v','prores_ks','-profile:v','2','-pix_fmt','yuv422p10le']),
      ('prores4444.mov',['-c:v','prores_ks','-profile:v','4','-pix_fmt','yuva444p10le']),
      ('vp9_10.mkv',['-c:v','libvpx-vp9','-lossless','1','-deadline','good','-cpu-used','8','-pix_fmt','yuv444p10le']),
      ('av1_10.mkv',['-c:v','libaom-av1','-crf','0','-cpu-used','8','-pix_fmt','yuv444p10le']),
      ('ffv1_rgb16.mkv',['-c:v','ffv1','-pix_fmt','gbrp16le']),
    ]
    for name,opts in specs:
        out=d/name
        cmd=[ff,'-v','error','-y','-f','rawvideo','-pixel_format','yuv444p10le','-video_size',f'{w}x{h}','-framerate','30','-i',str(d/'input.yuv'),'-threads','2','-filter_threads','2',*opts,'-color_range','tv','-colorspace','bt709','-color_trc','bt709','-color_primaries','bt709',str(out)]
        try:
            subprocess.run(cmd,check=True,capture_output=True,timeout=60)
            meta=subprocess.run([fp,'-v','error','-select_streams','v:0','-show_entries','stream=codec_name,profile,pix_fmt,color_range,color_space,color_transfer,color_primaries','-of','json',str(out)],check=True,capture_output=True,timeout=15)
            print(name,json.dumps(json.loads(meta.stdout)['streams'][0]),flush=True)
            result=subprocess.run([probe,str(out)],capture_output=True,text=True,timeout=60)
            print(result.stdout,flush=True)
            if result.returncode: print('PROBE FAILED',result.returncode,result.stderr[-1000:],flush=True)
        except (subprocess.SubprocessError,ValueError) as e:
            print(name,'UNVERIFIED',str(e),getattr(e,'stderr',b'')[-1000:],flush=True)
    # Float RGB still with negative and above-white samples, stored as EXR.
    (d/'float.gbr').write_bytes(b''.join(struct.pack('<f',-0.25+2.25*x/(w-1)) for _ in range(3*h) for x in range(w)))
    try:
        subprocess.run([ff,'-v','error','-y','-f','rawvideo','-pixel_format','gbrpf32le','-video_size',f'{w}x{h}','-i',str(d/'float.gbr'),'-frames:v','1','-c:v','exr','-pix_fmt','gbrpf32le',str(d/'float.exr')],check=True,capture_output=True,timeout=30)
        result=subprocess.run([probe,str(d/'float.exr')],capture_output=True,text=True,timeout=45)
        print('float.exr',result.returncode,result.stdout,result.stderr[-1000:],flush=True)
    except subprocess.SubprocessError as e: print('float.exr UNVERIFIED',e,flush=True)
