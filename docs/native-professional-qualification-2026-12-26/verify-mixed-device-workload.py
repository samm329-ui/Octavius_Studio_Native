"""Run a silent device session alone and with GPU export and waveform analysis."""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

import psutil

native, ffmpeg, ffprobe = sys.argv[1:4]


def run(args):
    return subprocess.run(args, check=True, capture_output=True, timeout=120).stdout


def gpu_samples(stop, samples):
    if not shutil.which('nvidia-smi'):
        return
    while not stop.is_set():
        try:
            raw = run(['nvidia-smi', '--query-gpu=memory.used,utilization.gpu',
                       '--format=csv,noheader,nounits']).decode()
            samples.extend(tuple(int(x.strip()) for x in line.split(',')) for line in raw.splitlines())
        except (ValueError, OSError, subprocess.SubprocessError):
            return
        stop.wait(.8)


with tempfile.TemporaryDirectory(prefix='octavius-mixed-device-') as tmp:
    root = Path(tmp)
    if os.environ.get('OCTAVIUS_AUDIT_PRECISION_PROBE'):
        edit=bool(os.environ.get('OCTAVIUS_AUDIT_PRECISION_EDIT'))
        fixtures=[
            ('h264-10', 'source.mp4', ['-c:v','libx264','-profile:v','high10','-pix_fmt','yuv420p10le']),
            ('hevc-10', 'hevc.mp4', ['-c:v','libx265','-x265-params','pools=none:frame-threads=1:log-level=error',
                                    '-profile:v','main10','-pix_fmt','yuv420p10le','-tag:v','hvc1']),
            ('prores-4444', 'prores.mov', ['-c:v','prores_ks','-profile:v','4','-pix_fmt','yuva444p10le']),
            ('ffv1-10', 'source10.mkv', ['-c:v','ffv1','-level','3','-pix_fmt','yuv444p10le']),
            ('ffv1-16', 'source.mkv', ['-c:v','ffv1','-level','3','-pix_fmt','yuv444p16le']),
        ]
        failures=[]
        for label,name,options in fixtures:
            if edit and label=='ffv1-16':
                continue
            selected=os.environ.get('OCTAVIUS_AUDIT_PRECISION_FILTER')
            if selected and label not in selected.split(','):
                continue
            path=root/name
            audio_fixture=bool(os.environ.get('OCTAVIUS_AUDIT_PRECISION_AUDIO'))
            audio_input=['-f','lavfi','-i','sine=frequency=440:sample_rate=48000'] if audio_fixture else []
            audio_output=['-map','0:v:0','-map','1:a:0','-c:a','aac'] if audio_fixture else []
            run([ffmpeg,'-v','error','-filter_threads','1','-f','lavfi','-i',
                 'testsrc2=size=640x360:rate=30',*audio_input,'-t','2','-threads','2',*options,*audio_output,str(path)])
            info=run([ffprobe,'-v','error','-select_streams','v:0','-show_entries',
                      'stream=codec_name,profile,pix_fmt,bits_per_raw_sample,width,height',
                      '-of','json',str(path)]).decode()
            print('precision_fixture',label,info,flush=True)
            test='preview_precision_edit_probe' if edit else 'preview_precision_probe'
            child=subprocess.run([native,'--exact','tests::mixed_device_audit::'+test,
                            '--ignored','--nocapture','--test-threads=1'],
                           env=dict(os.environ,OCTAVIUS_AUDIT_MIXED_DIR=str(root),
                                    OCTAVIUS_AUDIT_SOURCE=str(path)))
            print('precision_child',label,'exit',child.returncode,flush=True)
            if child.returncode:
                failures.append(label)
            select=['-vf',r'select=eq(n\,45)','-fps_mode','passthrough'] if edit else []
            reference=run([ffmpeg,'-v','error','-filter_threads','1','-threads','1','-i',str(path),
                           *select,'-frames:v','1','-threads','1','-pix_fmt','rgba','-f','rawvideo','-'])
            if edit:
                import numpy as np
                all_bytes=run([ffmpeg,'-v','error','-filter_threads','1','-threads','1','-i',str(path),
                               '-fps_mode','passthrough','-threads','1','-pix_fmt','rgba','-f','rawvideo','-'])
                all_frames=np.frombuffer(all_bytes,dtype=np.uint8).reshape(-1,360,640,4)
                sampled=all_frames[:,::8,::8,:].astype(np.int16)
            for output in sorted(root.glob('preview-*.rgba')):
                data=output.read_bytes()
                expected=reference
                if edit and output.name=='preview-zero.rgba':
                    expected=run([ffmpeg,'-v','error','-filter_threads','1','-threads','1','-i',str(path),
                                  '-frames:v','1','-threads','1','-pix_fmt','rgba','-f','rawvideo','-'])
                assert len(data)==len(expected)==640*360*4
                mae=sum(abs(a-b) for a,b in zip(data,expected))/len(data)
                print('precision_reference',label,output.name,'rgba_mae',round(mae,6),
                      'opaque_black',data==bytes([0,0,0,255])*(640*360),
                      'range',min(data),max(data),flush=True)
                if edit:
                    actual=np.frombuffer(data,dtype=np.uint8).reshape(360,640,4)[::8,::8,:].astype(np.int16)
                    distances=np.abs(sampled-actual).mean(axis=(1,2,3))
                    best=np.argsort(distances)[:3]
                    print('precision_frame_identity',label,output.name,
                          [(int(i),round(float(distances[i]),4)) for i in best],flush=True)
                output.unlink()
        if failures:
            raise SystemExit('native precision probe failed for: '+', '.join(failures))
        raise SystemExit(0)
    run([ffmpeg, '-v', 'error', '-f', 'lavfi', '-i', 'testsrc2=size=640x360:rate=30',
         '-t', '4', '-c:v', 'libx264', '-threads', '2', '-pix_fmt', 'yuv420p', str(root/'source.mp4')])
    identity = bool(os.environ.get('OCTAVIUS_AUDIT_IDENTITY_PROBE'))
    composition = bool(os.environ.get('OCTAVIUS_AUDIT_COMPOSITION_PROBE'))
    if identity or composition:
        run([ffmpeg, '-v', 'error', '-filter_threads', '1', '-threads', '1', '-i', str(root/'source.mp4'),
             '-map', '0:v:0', '-fps_mode', 'passthrough', '-threads', '1',
             '-pix_fmt', 'rgba', '-f', 'rawvideo', str(root/'reference.rgba')])
        test = 'preview_identity_probe' if identity else 'preview_composition_probe'
        subprocess.run([native, '--exact', 'tests::mixed_device_audit::'+test,
                        '--ignored', '--nocapture', '--test-threads=1'],
                       env=dict(os.environ, OCTAVIUS_AUDIT_MIXED_DIR=str(root)), check=True)
        raise SystemExit(0)
    for name, source in [('silence', 'anullsrc=r=48000:cl=stereo'),
                         ('wave', 'sine=frequency=440:sample_rate=48000')]:
        run([ffmpeg, '-v', 'error', '-f', 'lavfi', '-i', source, '-t', '60',
             '-ac', '2', '-c:a', 'pcm_s16le', str(root/(name+'.wav'))])
    hashes = []
    modes=['preview','mixed-preview'] if os.environ.get('OCTAVIUS_AUDIT_PREVIEW_WORKLOAD') else ['single','mixed']
    for mode in modes:
        log_path = root/(mode+'.log')
        stop, gpu, cpu = threading.Event(), [], {}
        monitor = threading.Thread(target=gpu_samples, args=(stop, gpu), daemon=True)
        monitor.start()
        start = time.monotonic()
        with log_path.open('w', encoding='utf-8') as log:
            env=dict(os.environ, OCTAVIUS_AUDIT_MIXED_DIR=str(root), OCTAVIUS_AUDIT_MIXED_MODE=mode,
                     OCTAVIUS_EXPORT_PROFILE='1')
            child = subprocess.Popen([native, '--exact', 'tests::mixed_device_audit::mixed_device_workload',
                                      '--ignored', '--nocapture', '--test-threads=1'],
                                     stdout=log, stderr=subprocess.STDOUT, env=env)
            proc = psutil.Process(child.pid)
            peak_rss = peak_private = peak_count = samples = 0
            while child.poll() is None:
                try:
                    members = [proc, *proc.children(recursive=True)]
                except psutil.Error:
                    members = []
                rss = private = 0
                for member in members:
                    try:
                        mem = member.memory_info()
                        rss += mem.rss
                        private += getattr(mem, 'private', 0)
                        t = member.cpu_times()
                        key = (member.pid, member.create_time())
                        cpu[key] = max(cpu.get(key, 0), t.user+t.system)
                    except psutil.Error:
                        pass
                if psutil.virtual_memory().available < 300*2**20:
                    child.kill(); child.wait()
                    raise RuntimeError('Stopped owned probe under host memory pressure')
                peak_rss=max(peak_rss,rss); peak_private=max(peak_private,private)
                peak_count=max(peak_count,len(members)); samples+=1
                time.sleep(.2)
        stop.set(); monitor.join(timeout=5)
        contents=log_path.read_text(encoding='utf-8')
        if child.returncode:
            raise RuntimeError(contents[-4000:])
        assert '1 passed' in contents, 'native test did not run'
        print(mode, json.dumps(dict(wall_s=round(time.monotonic()-start,3), samples=samples,
              peak_tree_rss_mib=round(peak_rss/2**20,1), peak_tree_private_mib=round(peak_private/2**20,1),
              peak_processes=peak_count, sampled_cpu_s=round(sum(cpu.values()),2),
              gpu_global_samples=len(gpu), gpu_global_peak_mib=max((g[0] for g in gpu),default=None),
              gpu_global_peak_util_pct=max((g[1] for g in gpu),default=None))), flush=True)
        lines=contents.splitlines()
        clock=[line[line.index('sample wall_ms='):] for line in lines if 'sample wall_ms=' in line]
        summaries=[line for line in lines if any(key in line for key in
                   ('waveform_passes=', 'completed_exports=', 'device_status=', 'export index=', 'preview_frames=',
                    'preview_slow', 'preview_policy=', 'preview_backends='))]
        assert len(clock)==60, f'expected 60 clock samples, got {len(clock)}'
        print('clock_first',clock[0],flush=True)
        print('clock_last',clock[-1],flush=True)
        print('\n'.join(summaries),flush=True)
        if mode in ('preview','mixed-preview'):
            assert any('preview_frames=' in line for line in summaries), 'preview did not run'
        if mode in ('mixed','mixed-preview'):
            assert any('waveform_passes=' in line and not line.endswith('=0') for line in summaries)
            assert any('completed_exports=' in line and not line.endswith('=0') for line in summaries)
            outputs=sorted(root.glob('output-*.mp4'))
            assert outputs, 'no completed export'
            for output in outputs:
                meta=json.loads(run([ffprobe,'-v','error','-select_streams','v:0','-show_entries',
                     'stream=nb_frames,width,height','-of','json',str(output)]))['streams'][0]
                assert meta['nb_frames']=='120' and meta['width']==640 and meta['height']==360, meta
                hashes.append(run([ffmpeg,'-v','error','-threads','2','-i',str(output),'-map','0:v:0',
                                    '-f','hash','-hash','sha256','-']).decode().strip())
        time.sleep(2)
    print('decoded_exports',len(hashes),'distinct_hashes',len(set(hashes)),flush=True)
    assert len(set(hashes))==1, 'decoded exports differ'
