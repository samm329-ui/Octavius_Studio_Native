"""Compare the real export pipeline with independently decoded VFR intervals."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import wave

import numpy as np

root = Path(__file__).resolve().parents[2]
bin_dir = root / "apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin"
ffmpeg, ffprobe = bin_dir / "ffmpeg.exe", bin_dir / "ffprobe.exe"
exporter = Path(sys.argv[1]).resolve()
native_test = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else None
check_preview = '--preview' in sys.argv[3:]
gst = Path(os.environ["LOCALAPPDATA"]) / "Programs/gstreamer/1.0/msvc_x86_64/bin"
env = dict(os.environ, OCTAVIUS_FFMPEG=str(ffmpeg), OCTAVIUS_FFPROBE=str(ffprobe),
           PATH=str(bin_dir)+os.pathsep+str(gst)+os.pathsep+str(exporter.parent)+os.pathsep+os.environ["PATH"])

def frames(path):
    raw = subprocess.check_output([str(ffmpeg), "-v", "error", "-i", str(path), "-fps_mode", "passthrough",
        "-pix_fmt", "rgb24", "-f", "rawvideo", "-"], timeout=60)
    return np.frombuffer(raw, dtype=np.uint8).reshape(-1,72,128,3).astype(np.int16)

with tempfile.TemporaryDirectory(prefix="octavius-vfr-export-") as temp:
    work = Path(temp)
    source = work / "source.mp4"
    # A distinct tile pattern per frame makes identity robust to color conversion
    # and lossy export. The reference is decoded from the actual source file.
    rng=np.random.default_rng(24601)
    tiles=rng.integers(24,232,size=(50,9,16,3),dtype=np.uint8)
    pixels=tiles.repeat(8,axis=1).repeat(8,axis=2).tobytes()
    subprocess.run([str(ffmpeg), "-v", "error", "-y", "-filter_threads", "1", "-f", "rawvideo",
        "-pixel_format", "rgb24", "-video_size", "128x72", "-framerate", "25", "-i", "-",
        "-vf", "settb=expr=1/1000,setpts=40*N+20*mod(N\\,2)",
        "-fps_mode", "vfr", "-enc_time_base", "1:1000", "-c:v", "libx264", "-qp", "0",
        "-pix_fmt", "yuv420p", str(source)], input=pixels, check=True)
    meta=json.loads(subprocess.check_output([str(ffprobe), "-v", "error", "-select_streams", "v:0",
        "-show_entries", "frame=best_effort_timestamp_time", "-of", "json", str(source)], text=True))
    pts = [round(float(f["best_effort_timestamp_time"])*1000) for f in meta["frames"]]
    assert len(pts)==50 and len(set(b-a for a,b in zip(pts,pts[1:])))>1
    with wave.open(str(work/"source.wav"), "wb") as wav:
        wav.setparams((1,2,48000,0,"NONE","not compressed"))
        wav.writeframes(b"\0\0"*96000)
    reference=frames(source)
    assert len(reference)==len(pts)
    separation=min(float(np.abs(reference[i]-reference[j]).mean())
        for i in range(len(reference)) for j in range(i))
    print('reference_min_pairwise_rgb_mae',round(separation,3),flush=True)
    assert separation>20, 'frame identity patterns are insufficiently distinct'
    def identify(frame):
        errors=np.abs(reference-frame).mean(axis=(1,2,3))
        nearest=int(errors.argmin())
        return nearest, round(float(errors[nearest]),3)
    expected=[max(j for j,p in enumerate(pts) if p<=i*40) for i in range(50)]
    provider_ids={}
    preview_ids={}
    if native_test:
        probe_env=dict(env, OCTAVIUS_AUDIT_VFR_SOURCE=str(source),
            OCTAVIUS_AUDIT_VFR_TIMES=','.join(str(i*40) for i in range(50)),
            PATH=str(native_test.parent)+os.pathsep+env['PATH'])
        for key in ('OCTAVIUS_AUDIT_VFR_GSTREAMER','OCTAVIUS_AUDIT_VFR_LIVE'):
            probe_env.pop(key,None)
        probe=subprocess.run([str(native_test),'variable_frame_delivery','--ignored','--nocapture'],
            env=probe_env,capture_output=True,text=True,timeout=180)
        probe.check_returncode()
        timestamps={int(i):float(pts_ms) for i,pts_ms in re.findall(
            r'audit_vfr_frame (\d+) [\d.]+ ([\d.]+)',probe.stdout)}
        assert len(timestamps)==50, (len(timestamps),probe.stdout[-1500:])
        for i in range(50):
            frame=np.fromfile(work/'frames'/f'{i:02}.rgba',dtype=np.uint8).reshape(72,128,4)[:,:,:3].astype(np.int16)
            nearest,mae=identify(frame)
            provider_ids[i]=nearest
            print('provider_frame',i,'expected',expected[i],'nearest',nearest,'reported_pts',timestamps[i],'mae',mae,flush=True)
        if check_preview:
            preview_env=dict(probe_env, OCTAVIUS_AUDIT_VFR_GSTREAMER='1',
                OCTAVIUS_AUDIT_VFR_LIVE='1', OCTAVIUS_AUDIT_VFR_TIMES=','.join(str(i*40) for i in range(12)))
            preview=subprocess.run([str(native_test),'variable_frame_delivery','--ignored','--nocapture'],
                env=preview_env,capture_output=True,text=True,timeout=60)
            print('preview_probe_exit',preview.returncode,flush=True)
            for index,reported in re.findall(r'audit_vfr_frame (\d+) [\d.]+ ([\d.]+)',preview.stdout):
                i=int(index)
                frame=np.fromfile(work/'frames'/f'{i:02}.rgba',dtype=np.uint8).reshape(72,128,4)[:,:,:3].astype(np.int16)
                nearest,mae=identify(frame)
                preview_ids[i]=nearest
                print('preview_frame',i,'expected',expected[i],'nearest',nearest,'reported_pts',reported,'mae',mae,flush=True)
            print('preview_probe_errors',re.findall(r'audit_vfr_error (\d+) ([\d.]+) (.*)',preview.stdout),flush=True)
    for profile in ("rgba8_fast", "fp16"):
        config=dict(env, OCTAVIUS_PROFILE_W="128", OCTAVIUS_PROFILE_H="72", OCTAVIUS_PROFILE_FPS="25",
            OCTAVIUS_PROFILE_FRAMES="50", OCTAVIUS_PROFILE_RUNS="1", OCTAVIUS_PROFILE_OUT=str(work),
            OCTAVIUS_PROFILE_RENDERING=profile)
        for key in ("OCTAVIUS_PROFILE_MULTILAYER", "OCTAVIUS_PROFILE_OVERLAY8", "OCTAVIUS_PREVIEW_MAX_EDGE"):
            config.pop(key, None)
        output=work/"out-0.mp4"
        if output.exists(): output.unlink()
        run=subprocess.run([str(exporter)], env=config, cwd=work, capture_output=True, text=True, timeout=120)
        print("export_run", profile, "exit", run.returncode, flush=True)
        print("\n".join(s for s in (run.stdout+run.stderr).splitlines() if "RUN 0:" in s or "error" in s.lower())[-4000:], flush=True)
        run.check_returncode()
        assert output.is_file(), "export did not produce a file"
        output_meta=json.loads(subprocess.check_output([str(ffprobe), '-v','error',
            '-select_streams','v:0','-show_entries',
            'frame=best_effort_timestamp_time:stream=codec_name,pix_fmt,width,height',
            '-of','json',str(output)],text=True))
        output_pts=[float(f['best_effort_timestamp_time'])*1000 for f in output_meta['frames']]
        assert len(output_pts)==50 and max(abs(t-i*40) for i,t in enumerate(output_pts))<1, output_pts
        print('output_stream',profile,output_meta['streams'][0],'pts_grid_verified',flush=True)
        decoded=frames(output)
        assert len(decoded)==50, len(decoded)
        mismatches=0
        provider_matches=0
        for i, frame in enumerate(decoded):
            errors=np.abs(reference-frame).mean(axis=(1,2,3))
            nearest=int(errors.argmin())
            mismatches += nearest != expected[i]
            provider_matches += provider_ids.get(i)==nearest
            print("export_frame", profile, i, "expected", expected[i], "nearest", nearest,
                  "source_pts", pts[nearest], "mae", round(float(errors[nearest]),3), flush=True)
        print("export_summary", profile, "interval_mismatches", mismatches, "frames", len(decoded), flush=True)
        if native_test:
            print('provider_export_identity_matches',profile,provider_matches,'of',len(decoded),flush=True)
        if preview_ids:
            print('preview_export_identity_matches',profile,
                sum(preview_ids[i]==identify(decoded[i])[0] for i in preview_ids),'of',len(preview_ids),flush=True)
