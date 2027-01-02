"""Exercise one live audio session before and after raising a Windows job limit.

An early process abort is a failed recovery, not a successful pressure test.
The stress executable must be built from the current source.
"""
import argparse
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

from run_memory_pressure_qualification import ExtendedLimit


def run_case(exe, runtime, sources, output, low, high, timeout, registry, allocation_test=False, expect_deferred=False):
    kernel = ctypes.WinDLL('kernel32', use_last_error=True)
    kernel.CreateJobObjectW.argtypes = [ctypes.c_void_p, wintypes.LPCWSTR]
    kernel.CreateJobObjectW.restype = wintypes.HANDLE
    kernel.SetInformationJobObject.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD]
    kernel.AssignProcessToJobObject.argtypes = [wintypes.HANDLE, wintypes.HANDLE]
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    job = kernel.CreateJobObjectW(None, None)
    if not job:
        raise ctypes.WinError(ctypes.get_last_error())
    info = ExtendedLimit()
    info.BasicLimitInformation.LimitFlags = 0x200 | 0x2000

    def limit(mib):
        info.JobMemoryLimit = mib * 1024 * 1024
        if not kernel.SetInformationJobObject(job, 9, ctypes.byref(info), ctypes.sizeof(info)):
            raise ctypes.WinError(ctypes.get_last_error())

    process = None
    released = False
    try:
        limit(low)
        with tempfile.TemporaryDirectory(prefix='octavius-recovery-') as temp:
            rendezvous = Path(temp)
            if registry:
                shutil.copy2(registry, rendezvous / 'registry.bin')
            env = os.environ.copy()
            env.update(PATH=str(runtime / 'bin') + os.pathsep + env.get('PATH', ''),
                       GST_PLUGIN_PATH_1_0=str(runtime / 'lib/gstreamer-1.0'),
                       GST_PLUGIN_PATH=str(runtime / 'lib/gstreamer-1.0'),
                       GST_PLUGIN_SYSTEM_PATH='',
                       GST_PLUGIN_SYSTEM_PATH_1_0='',
                       GST_PLUGIN_SCANNER_1_0=str(runtime / 'libexec/gstreamer-1.0/gst-plugin-scanner.exe'),
                       GST_REGISTRY=str(rendezvous / 'registry.bin'),
                       OCTAVIUS_LIVE_AUDIO_READER='gstreamer',
                       OCTAVIUS_STRESS_RECOVERY_DIR=temp)
            if sources:
                env['OCTAVIUS_STRESS_SOURCES'] = json.dumps([str(p.resolve()) for p in sources])
            if expect_deferred:
                env['OCTAVIUS_STRESS_EXPECT_DEFERRED'] = '1'
            with (output / f'{low}-stdout.jsonl').open('wb') as stdout, (output / f'{low}-stderr.log').open('wb') as stderr:
                command = ([str(exe), 'tests::pcm_allocation_recovers_after_job_limit_increase',
                            '--ignored', '--exact', '--nocapture'] if allocation_test else [str(exe), '10', '4'])
                process = subprocess.Popen(command, env=env, stdout=stdout, stderr=stderr)
                if not kernel.AssignProcessToJobObject(job, wintypes.HANDLE(int(process._handle))):
                    process.kill()
                    raise ctypes.WinError(ctypes.get_last_error())
                deadline = time.monotonic() + timeout
                while process.poll() is None and time.monotonic() < deadline:
                    marker = rendezvous / 'pressure-observed'
                    if not released and marker.exists():
                        # Do not count a session with failed initial seeks as recovery.
                        try:
                            initial_failures = int(marker.read_text())
                        except (ValueError, OSError):
                            time.sleep(0.01)
                            continue
                        limit(high)
                        (rendezvous / 'pressure-released').touch()
                        released = True
                    time.sleep(0.02)
                timed_out = process.poll() is None
                if timed_out:
                    process.kill()
                code = process.wait()
            return dict(initial_mib=low, released_mib=high, pressure_released=released,
                        initial_failures=initial_failures if released else None,
                        exit_code=code, timed_out=timed_out,
                        passed=released and initial_failures == 0 and code == 0 and not timed_out)
    finally:
        kernel.CloseHandle(job)
        if process is not None and process.poll() is None:
            process.wait()


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--exe', required=True, type=Path)
    p.add_argument('--runtime', required=True, type=Path)
    p.add_argument('--output', required=True, type=Path)
    p.add_argument('--sources', nargs='+', type=Path)
    p.add_argument('--registry', type=Path, help='Prewarmed registry for this exact runtime path')
    p.add_argument('--allocation-test', action='store_true', help='Run the PCM allocation test executable')
    p.add_argument('--expect-deferred', action='store_true', help='Wait for the reader admission pressure event before raising the limit')
    p.add_argument('--limits-mib', nargs='+', type=int, default=[96, 160])
    p.add_argument('--released-mib', type=int, default=384)
    p.add_argument('--timeout', type=float, default=120)
    args = p.parse_args()
    if os.name != 'nt' or min(args.limits_mib) <= 0 or args.released_mib < max(args.limits_mib) or args.timeout <= 0:
        p.error('requires Windows and valid increasing memory limits')
    if (not args.exe.is_file() or not args.runtime.is_dir() or
        (args.registry and not args.registry.is_file()) or any(not s.is_file() for s in args.sources or [])):
        p.error('executable, runtime and sources must exist')
    args.output.mkdir(parents=True, exist_ok=True)
    results = []
    for low in args.limits_mib:
        results.append(run_case(args.exe.resolve(), args.runtime.resolve(), args.sources, args.output, low,
                                args.released_mib, args.timeout, args.registry, args.allocation_test, args.expect_deferred))
        (args.output / 'summary.json').write_text(json.dumps(results, indent=2), encoding='utf-8')
        print(json.dumps(results[-1]), flush=True)
    return int(any(not r['passed'] for r in results))


if __name__ == '__main__':
    raise SystemExit(main())
