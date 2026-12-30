"""Bounded current-source export probe. Requires the compiled export_profile example, FFmpeg and psutil."""
import argparse, json, os, pathlib, struct, subprocess, tempfile, time
import psutil

def run(args, **kw):
    return subprocess.run(args, check=True, **kw)

def main():
    ap=argparse.ArgumentParser(); ap.add_argument('executable', type=pathlib.Path); ns=ap.parse_args()
    with tempfile.TemporaryDirectory(prefix='octavius-export-precision-') as tmp:
        d=pathlib.Path(tmp); w,h,n=1024,64,3
        y=b''.join(struct.pack('<H',round(64+x*876/(w-1))) for _ in range(h) for x in range(w))
        uv=struct.pack('<H',512)*(w*h)
        (d/'source.yuv').write_bytes((y+uv+uv)*n)
        run(['ffmpeg','-v','error','-y','-f','rawvideo','-pixel_format','yuv444p10le','-video_size',f'{w}x{h}','-framerate','30','-i',str(d/'source.yuv'),'-c:v','libx264','-qp','0','-pix_fmt','yuv444p10le','-color_range','tv','-colorspace','bt709','-color_trc','bt709','-color_primaries','bt709',str(d/'source.mp4')])
        run(['ffmpeg','-v','error','-y','-f','lavfi','-i','sine=frequency=440:sample_rate=48000','-t','0.1',str(d/'source.wav')])
        def probe(p):
            return json.loads(run(['ffprobe','-v','error','-select_streams','v:0','-show_entries','stream=codec_name,pix_fmt,width,height,color_range,color_space,color_transfer,color_primaries','-of','json',str(p)],capture_output=True).stdout)['streams'][0]
        print('source',json.dumps(probe(d/'source.mp4')),flush=True)
        for profile in ['rgba8_fast','fp16']:
            env=os.environ.copy(); env.update(OCTAVIUS_PROFILE_W=str(w),OCTAVIUS_PROFILE_H=str(h),OCTAVIUS_PROFILE_FPS='30',OCTAVIUS_PROFILE_FRAMES=str(n),OCTAVIUS_PROFILE_RUNS='1',OCTAVIUS_PROFILE_OUT=str(d),OCTAVIUS_PROFILE_RENDERING=profile)
            for k in ['OCTAVIUS_PROFILE_MULTILAYER','OCTAVIUS_PREVIEW_MAX_EDGE']: env.pop(k,None)
            out=d/'out-0.mp4'
            if out.exists(): out.unlink()
            log=d/f'{profile}.log'; start=time.monotonic(); peak=0
            with log.open('wb') as f:
                proc=subprocess.Popen([str(ns.executable.resolve())],env=env,stdout=f,stderr=subprocess.STDOUT)
                root=psutil.Process(proc.pid)
                while proc.poll() is None:
                    try:
                        children=root.children(recursive=True); rss=0
                        for p in [root]+children:
                            try: rss+=p.memory_info().rss
                            except psutil.NoSuchProcess: pass
                        peak=max(peak,rss)
                        if peak>2*1024**3 or time.monotonic()-start>90 or psutil.virtual_memory().available<256*1024**2:
                            for p in reversed(children):
                                try: p.kill()
                                except psutil.NoSuchProcess: pass
                            proc.kill(); proc.wait(); raise RuntimeError('host pressure or timeout')
                    except psutil.NoSuchProcess: pass
                    time.sleep(.1)
                proc.wait()
            lines=[s for s in log.read_text(errors='replace').splitlines() if 'RUN 0:' in s]
            print(profile,'exit',proc.returncode,'peak_MiB',round(peak/1024**2,1),*lines,flush=True)
            if not out.exists(): continue
            print(profile,'output',json.dumps(probe(out)),flush=True)
            raw=run(['ffmpeg','-v','error','-i',str(out),'-frames:v','1','-pix_fmt','yuv420p','-f','rawvideo','-'],capture_output=True).stdout
            print(profile,'decoded_luma_levels',len(set(raw[:w*h])),flush=True)

if __name__=='__main__': main()
