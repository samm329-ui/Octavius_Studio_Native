"""Sample the process tree during sequential and overlapping in-process exports."""
import json
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

import psutil

native, ffmpeg, ffprobe = sys.argv[1:4]
mixed = '--mixed' in sys.argv[4:]


def run(args):
    return subprocess.run(args, check=True, capture_output=True, timeout=120).stdout


def sample(proc, cpu):
    try:
        members = [proc, *proc.children(recursive=True)]
    except psutil.Error:
        return 0, 0, 0
    ws = private = 0
    for member in members:
        try:
            mem = member.memory_info()
            ws += mem.rss
            private += getattr(mem, 'private', 0)
            key = (member.pid, member.create_time())
            times = member.cpu_times()
            cpu[key] = max(cpu.get(key, 0), times.user + times.system)
        except psutil.Error:
            pass
    return ws, private, len(members)


def gpu_sample(stop, samples):
    if not shutil.which('nvidia-smi'):
        return
    while not stop.is_set():
        try:
            raw = run(['nvidia-smi', '--query-gpu=memory.used,utilization.gpu',
                       '--format=csv,noheader,nounits']).decode()
            samples.extend(tuple(int(v.strip()) for v in line.split(','))
                           for line in raw.splitlines())
        except (ValueError, OSError, subprocess.SubprocessError):
            return
        stop.wait(.8)


with tempfile.TemporaryDirectory(prefix='octavius-resource-overlap-') as tmp:
    root = Path(tmp)
    run([ffmpeg, '-v', 'error', '-filter_threads', '1', '-f', 'lavfi', '-i', 'testsrc2=size=640x360:rate=30',
         '-t', '4', '-c:v', 'libx264', '-threads', '2', '-pix_fmt', 'yuv420p', str(root / 'source.mp4')])
    if mixed:
        run([ffmpeg, '-v', 'error', '-f', 'lavfi', '-i', 'sine=frequency=440:sample_rate=48000',
             '-t', '60', '-ac', '2', '-c:a', 'pcm_s16le', str(root / 'wave.wav')])
    hashes = []
    runs = ([('single1', 'single'), ('mixed1', 'mixed'), ('mixed2', 'mixed'), ('single2', 'single')]
            if mixed else [('seq1', 'sequential'), ('con1', 'concurrent'),
                           ('con2', 'concurrent'), ('seq2', 'sequential')])
    outputs = (0,) if mixed else (0, 1)
    for label, mode in runs:
        for index in outputs:
            (root / f'output-{index}.mp4').unlink(missing_ok=True)
        with (root / f'{label}.log').open('w', encoding='utf-8') as log:
            stop, gpu, cpu = threading.Event(), [], {}
            monitor = threading.Thread(target=gpu_sample, args=(stop, gpu), daemon=True)
            monitor.start()
            start = time.monotonic()
            child = subprocess.Popen([native, str(root), mode], stdout=log, stderr=subprocess.STDOUT)
            process = psutil.Process(child.pid)
            peak_ws = peak_private = peak_count = samples = 0
            while child.poll() is None:
                ws, private, count = sample(process, cpu)
                if psutil.virtual_memory().available < 300 * 2**20:
                    for member in process.children(recursive=True):
                        member.kill()
                    process.kill()
                    child.wait()
                    raise RuntimeError('Stopped the probe under host memory pressure')
                peak_ws, peak_private, peak_count = max(peak_ws, ws), max(peak_private, private), max(peak_count, count)
                samples += 1
                time.sleep(.2)
            stop.set()
            monitor.join(timeout=5)
            if child.returncode:
                raise RuntimeError((root / f'{label}.log').read_text(encoding='utf-8'))
        print(label, mode, json.dumps(dict(wall_s=round(time.monotonic()-start, 3), samples=samples,
              peak_tree_rss_mib=round(peak_ws/2**20, 1), peak_tree_private_mib=round(peak_private/2**20, 1),
              peak_process_count=peak_count, sampled_cpu_s=round(sum(cpu.values()), 2),
              gpu_global_samples=len(gpu), gpu_global_peak_mib=max((g[0] for g in gpu), default=None),
              gpu_global_peak_util_pct=max((g[1] for g in gpu), default=None))), flush=True)
        print((root / f'{label}.log').read_text(encoding='utf-8')[-2500:], flush=True)
        for index in outputs:
            output = root / f'output-{index}.mp4'
            meta = json.loads(run([ffprobe, '-v', 'error', '-select_streams', 'v:0', '-show_entries',
                'stream=nb_frames,width,height,r_frame_rate', '-of', 'json', str(output)]))['streams'][0]
            assert meta['nb_frames'] == '120' and meta['width'] == 640 and meta['height'] == 360, meta
            digest = run([ffmpeg, '-v', 'error', '-threads', '2', '-i', str(output), '-map', '0:v:0', '-f', 'hash', '-hash', 'sha256', '-']).decode().strip()
            hashes.append(digest)
        print('decoded_hashes', hashes[-len(outputs):], flush=True)
        time.sleep(2)
    print('all_decoded_hashes_equal', len(set(hashes)) == 1, flush=True)
