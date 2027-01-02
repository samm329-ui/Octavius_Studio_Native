"""Launch isolated Octavius instances for a same-project desktop A/B run.

Windows only. Requires psutil, Node with WebSocket support, and a freshly built
embedded-frontend shell. The script refuses project injection unless a
WebView2 process advertises the new temporary profile.
"""
import argparse
import json
import mmap
import threading
import uuid
import queue
import os
from pathlib import Path
import shutil
import socket
import subprocess
import tempfile
import time

import psutil
from measure_process_tree import sample_tree


def free_port():
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        return sock.getsockname()[1]


def profile_processes(profile):
    found = []
    needle = str(profile).lower()
    for p in psutil.process_iter(['name', 'cmdline']):
        try:
            if (p.info['name'] or '').lower() == 'msedgewebview2.exe' and needle in ' '.join(p.info['cmdline'] or []).lower():
                found.append(p)
        except psutil.Error:
            pass
    return found


def run_reader(args, reader):
    root = Path(tempfile.mkdtemp(prefix='octavius-qualification-')).resolve()
    profile = root / 'webview'
    for name in ('roaming', 'local'):
        (root / name).mkdir()
    port = free_port()
    env = os.environ.copy()
    env.pop('OCTAVIUS_QUALIFY_STALE_START_MS', None)
    if args.stale_start_ms:
        env['OCTAVIUS_QUALIFY_STALE_START_MS'] = str(args.stale_start_ms)
    env.update(APPDATA=str(root / 'roaming'), LOCALAPPDATA=str(root / 'local'),
               WEBVIEW2_USER_DATA_FOLDER=str(profile),
               WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=f'--remote-debugging-port={port}',
               OCTAVIUS_GSTREAMER_RUNTIME=str(args.runtime.resolve()),
               OCTAVIUS_PREVIEW_DIAGNOSTICS='1', OCTAVIUS_AUDIO_DIAGNOSTICS='1',
               OCTAVIUS_GST_AUDIO_DIAGNOSTICS='1', OCTAVIUS_AUDIO_STAGE_TRACE='1',
               OCTAVIUS_PREVIEW_DIAGNOSTIC_DIR=str(args.output.resolve()), OCTAVIUS_HWACCEL='none')
    if env.get('OCTAVIUS_PIPELINE_TRACE') == '1':
        env['OCTAVIUS_PIPELINE_TRACE_DIR'] = str(args.output.resolve())
    if args.quiet_diagnostics:
        for key in ('OCTAVIUS_AUDIO_DIAGNOSTICS', 'OCTAVIUS_GST_AUDIO_DIAGNOSTICS',
                    'OCTAVIUS_AUDIO_STAGE_TRACE'):
            env.pop(key, None)
    if args.packaged_runtime:
        # Exercise executable-relative discovery without a development SDK override.
        for key in list(env):
            if key.upper().startswith(('GST_', 'GSTREAMER_', 'OCTAVIUS_GSTREAMER_')):
                env.pop(key, None)
        env['PATH'] = os.pathsep.join(part for part in env.get('PATH', '').split(os.pathsep)
                                     if 'gstreamer' not in part.lower())
    else:
        env['PATH'] = str(args.runtime.resolve() / 'bin') + os.pathsep + env.get('PATH', '')
    if reader == 'gstreamer':
        env['OCTAVIUS_LIVE_AUDIO_READER'] = 'gstreamer'
        if args.bundled_worker:
            env['OCTAVIUS_GST_AUDIO_WORKER'] = 'bundled'
        elif args.worker:
            env['OCTAVIUS_GST_AUDIO_WORKER'] = str(args.worker.resolve())
        else:
            env.pop('OCTAVIUS_GST_AUDIO_WORKER', None)
        if args.worker_fail_once:
            env['OCTAVIUS_QUALIFY_GST_WORKER_FAIL_ONCE'] = '1'
        else:
            env.pop('OCTAVIUS_QUALIFY_GST_WORKER_FAIL_ONCE', None)
        if args.worker_metrics:
            env['OCTAVIUS_GST_WORKER_METRICS'] = '1'
        else:
            env.pop('OCTAVIUS_GST_WORKER_METRICS', None)
    else:
        env.pop('OCTAVIUS_LIVE_AUDIO_READER', None)
        env.pop('OCTAVIUS_GST_AUDIO_WORKER', None)
        env.pop('OCTAVIUS_QUALIFY_GST_WORKER_FAIL_ONCE', None)
        env.pop('OCTAVIUS_GST_WORKER_METRICS', None)
    stem = args.output / reader
    if args.startup_trace:
        env["OCTAVIUS_SEEK_DEVICE_TRACE"] = "1"
        env["OCTAVIUS_SEEK_DEVICE_TRACE_PATH"] = str(stem.resolve()) + "-startup"
    app = node = replay = replay_map = resources = signal_thread = replay_log = None
    replay_result = None
    replay_errors = []
    signal_stop = threading.Event()
    modules = set()
    module_errors = set()
    next_module_sample = 0.0
    try:
        with Path(str(stem) + '-app.log').open('wb') as log, \
             Path(str(stem) + '-tree.jsonl').open('w', encoding='utf-8') as tree:
            app = subprocess.Popen([str(args.exe.resolve())], env=env, stdout=log, stderr=log)
            signal_path = root / 'playback-start.signal'
            if args.replay_mode:
                from qualify_persistent_gst_worker import runtime_env, CAPACITY
                name = 'Local\\OctaviusGst-replay-' + uuid.uuid4().hex
                replay_map = mmap.mmap(-1, CAPACITY, tagname=name)
                replay_env = runtime_env(args.runtime.resolve(), root / 'replay-registry.bin')
                replay_env['OCTAVIUS_PIPELINE_TRACE'] = '1'
                replay_env['OCTAVIUS_PIPELINE_TRACE_DIR'] = str(args.output.resolve())
                replay_log = Path(str(stem) + '-replay-stderr.log').open('wb')
                replay = subprocess.Popen([str(args.worker.resolve()), '--qualify-replay',
                    str(args.replay_schedule.resolve()), args.replay_mode, name],
                    env=replay_env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=replay_log)
                ready_queue = queue.Queue()
                threading.Thread(target=lambda: ready_queue.put(replay.stdout.readline()), daemon=True).start()
                try:
                    ready = json.loads(ready_queue.get(timeout=90))
                except (ValueError, queue.Empty) as error:
                    raise RuntimeError('replay failed to become ready') from error
                if not ready.get('ready'):
                    raise RuntimeError('invalid replay readiness')
            def signal_playback():
                from windows_media_resource_trace import qpc_us
                while not signal_stop.wait(.01):
                    if signal_path.exists():
                        Path(str(stem) + '-playback-start.json').write_text(
                            json.dumps({'observed_qpc_us':qpc_us()}), encoding='utf-8')
                        if replay:
                            try:
                                replay.stdin.write(b'go\n')
                                replay.stdin.flush()
                            except OSError as error:
                                replay_errors.append(repr(error))
                        return
            signal_thread = threading.Thread(target=signal_playback, daemon=True)
            signal_thread.start()
            if args.resource_trace:
                from windows_media_resource_trace import ResourceTrace
                resources = ResourceTrace(str(stem) + '-resources.jsonl',
                    lambda: [p.pid for p in (app, replay) if p is not None], interval=.5)
                resources.start()
            deadline = time.monotonic() + 120
            endpoint = f'http://127.0.0.1:{port}'
            import urllib.request
            while time.monotonic() < deadline:
                if app.poll() is not None:
                    raise RuntimeError(f'desktop exited during startup: {app.returncode}')
                try:
                    with urllib.request.urlopen(endpoint + '/json', timeout=1) as response:
                        targets = json.load(response)
                    if any(t.get('type') == 'page' and t.get('url') != 'about:blank' for t in targets):
                        break
                except OSError:
                    pass
                time.sleep(0.5)
            else:
                raise RuntimeError('desktop CDP startup timed out')
            if not profile_processes(profile):
                raise RuntimeError('WebView2 temporary profile could not be verified; refusing project injection')
            with Path(str(stem) + '-runner.log').open('wb') as runner_log:
                command = ['node', 'tools/qualify_desktop_playback.mjs',
                    '--endpoint', endpoint, '--output', str(stem) + '-playback.jsonl',
                    '--seconds', str(args.seconds), '--start-ms', str(args.start_ms),
                    '--project', str(args.project.resolve()), '--isolated-profile', '--control', '--ui-transport']
                if args.verify_loopback:
                    command += ['--loopback-output', str(stem.resolve()) + '-loopback.jsonl']
                if args.active_edits:
                    command += ['--active-edits']
                command += ['--start-signal', str(signal_path)]
                node = subprocess.Popen(command,
                    stdout=runner_log, stderr=runner_log)
                start = time.monotonic()
                while node.poll() is None:
                    if app.poll() is not None or time.monotonic() - start > args.seconds + 150:
                        node.kill()
                        node.wait()
                        raise RuntimeError('desktop exited or qualification timed out')
                    sample = sample_tree(app.pid)
                    if sample:
                        sample['elapsed_ms'] = (time.monotonic() - start) * 1000
                        tree.write(json.dumps(sample) + '\n')
                        if time.monotonic() >= next_module_sample:
                            for member in sample['members']:
                                try:
                                    for mapping in psutil.Process(member['pid']).memory_maps(grouped=False):
                                        path = getattr(mapping, 'path', '')
                                        if path.lower().endswith(('.dll', '.exe')):
                                            modules.add((member['name'], path))
                                except (psutil.Error, OSError, NotImplementedError) as error:
                                    module_errors.add(str(error))
                            next_module_sample = time.monotonic() + 1
                    time.sleep(0.05)
                if node.returncode:
                    raise RuntimeError(f'playback probe failed: {node.returncode}')
    finally:
        signal_stop.set()
        if signal_thread:
            signal_thread.join(timeout=2)
        if resources:
            resources.close()
            Path(str(stem) + '-resource-status.json').write_text(json.dumps({
                'error': resources.error, 'thread_alive': resources.thread.is_alive(),
                'sampler_cpu_seconds': resources.cpu_seconds, 'sampler_wall_seconds': resources.wall_seconds,
                'samples': resources.samples, 'max_sample_us': resources.max_sample_us
            }, indent=2), encoding='utf-8')
        if replay:
            try:
                if replay.stdin and not replay.stdin.closed:
                    replay.stdin.close()
                replay.wait(timeout=15)
                replay_result = replay.stdout.read().decode(errors='replace')
            except (subprocess.TimeoutExpired, OSError) as error:
                replay_errors.append(repr(error))
                replay.kill()
                replay.wait()
            finally:
                replay.stdout.close()
            Path(str(stem) + '-replay-result.json').write_text(json.dumps({
                'exit_code': replay.returncode, 'output': replay_result, 'errors': replay_errors
            }, indent=2), encoding='utf-8')
        if replay_map:
            replay_map.close()
        if replay_log:
            replay_log.close()
        Path(str(stem) + '-modules.json').write_text(json.dumps({
            'sampled_modules': sorted(modules), 'sampling_errors': sorted(module_errors),
            'scope': 'Observed process-tree modules only; short-lived modules may be missed'
        }, indent=2), encoding='utf-8')
        # Only terminate processes created by this run or matching its unique profile.
        owned = profile_processes(profile)
        if app is not None:
            try:
                owned.extend(psutil.Process(app.pid).children(recursive=True))
            except psutil.Error:
                pass
            if app.poll() is None:
                app.terminate()
                try: app.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    app.kill()
                    app.wait()
        for p in owned:
            try: p.terminate()
            except psutil.Error: pass
        psutil.wait_procs(owned, timeout=5)
        for p in owned:
            try:
                if p.is_running(): p.kill()
            except psutil.Error:
                pass
        # Only remove the uniquely created temporary directory.
        if root.parent == Path(tempfile.gettempdir()).resolve() and root.name.startswith('octavius-qualification-'):
            shutil.rmtree(root, ignore_errors=True)


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--exe', required=True, type=Path)
    p.add_argument('--runtime', required=True, type=Path)
    p.add_argument('--project', required=True, type=Path)
    p.add_argument('--output', required=True, type=Path)
    p.add_argument('--seconds', type=float, default=30)
    p.add_argument('--trials', type=int, default=1, help='Alternating isolated A/B pairs')
    p.add_argument('--gstreamer-first', action='store_true', help='Reverse the first A/B pair')
    p.add_argument('--verify-loopback', action='store_true', help='Measure the default Windows render endpoint during playback')
    p.add_argument('--startup-trace', action='store_true', help='Capture bounded device and transport journals')
    p.add_argument('--stale-start-ms', type=int, default=0,
                   help='Inject one older audio plan in a debug build; requires --startup-trace')
    p.add_argument('--worker', type=Path, help='Opt into the experimental Rust GStreamer worker')
    p.add_argument('--bundled-worker', action='store_true',
                   help='Resolve the experimental worker beside the desktop executable')
    p.add_argument('--worker-fail-once', action='store_true', help='Terminate one worker in a debug build')
    p.add_argument('--worker-metrics', action='store_true', help='Record debug worker request timings')
    p.add_argument('--active-edits', action='store_true', help='Seek and edit volume in the isolated fixture')
    p.add_argument('--reader', choices=('both','legacy','gstreamer'), default='both')
    p.add_argument('--replay-mode', choices=('decode','publish','both'))
    p.add_argument('--replay-schedule', type=Path)
    p.add_argument('--resource-trace', action='store_true')
    p.add_argument('--quiet-diagnostics', action='store_true', help='Disable verbose decoder and audio stage logs')
    p.add_argument('--packaged-runtime', action='store_true', help='Use executable-relative runtime discovery without SDK overrides')
    p.add_argument('--start-ms', type=float, default=1000)
    args = p.parse_args()
    if os.name != 'nt' or args.seconds <= 0 or args.start_ms < 0 or args.trials < 1:
        p.error('requires Windows and valid duration and position')
    if args.stale_start_ms and (not args.startup_trace or not 100 <= args.stale_start_ms <= 5000
                                or args.start_ms < args.stale_start_ms):
        p.error('stale injection requires tracing and a start position at least as large as the offset (100–5000 ms)')
    if args.replay_mode and (args.reader != 'legacy' or not args.worker or not args.replay_schedule
                             or not args.replay_schedule.is_file()):
        p.error('replay requires --reader legacy, --worker and a valid --replay-schedule')
    if args.worker and args.bundled_worker:
        p.error('--worker and --bundled-worker are mutually exclusive')
    if (args.worker_fail_once or args.worker_metrics) and not (args.worker or args.bundled_worker):
        p.error('worker qualification options require a worker')
    if args.worker and not args.worker.is_file():
        p.error('worker executable does not exist')
    args.output.mkdir(parents=True, exist_ok=True)
    base_output = args.output
    for trial in range(args.trials):
        if args.trials > 1:
            args.output = base_output / f'trial-{trial + 1:02d}'
            args.output.mkdir(parents=True, exist_ok=True)
        reverse = bool(trial % 2) ^ args.gstreamer_first
        order = ('gstreamer', 'legacy') if reverse else ('legacy', 'gstreamer')
        for reader in (order if args.reader == 'both' else (args.reader,)):
            run_reader(args, reader)
            print(f'trial {trial + 1}: {reader} completed', flush=True)


if __name__ == '__main__':
    main()
