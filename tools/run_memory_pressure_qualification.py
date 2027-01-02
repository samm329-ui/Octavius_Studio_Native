"""Run only the supplied test executable inside a Windows job memory limit.

The limit applies to committed job memory, including descendants. Assignment
occurs immediately after launch, before the harness builds its media fixture.
Requires Windows and psutil. Never attaches to an existing desktop process.
"""
import argparse
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import subprocess
import time

from measure_process_tree import sample_tree


class BasicLimit(ctypes.Structure):
    _fields_ = [('PerProcessUserTimeLimit', ctypes.c_int64),
                ('PerJobUserTimeLimit', ctypes.c_int64),
                ('LimitFlags', wintypes.DWORD), ('MinimumWorkingSetSize', ctypes.c_size_t),
                ('MaximumWorkingSetSize', ctypes.c_size_t), ('ActiveProcessLimit', wintypes.DWORD),
                ('Affinity', ctypes.c_size_t), ('PriorityClass', wintypes.DWORD),
                ('SchedulingClass', wintypes.DWORD)]


class IoCounters(ctypes.Structure):
    _fields_ = [(name, ctypes.c_uint64) for name in
                ('ReadOperationCount', 'WriteOperationCount', 'OtherOperationCount',
                 'ReadTransferCount', 'WriteTransferCount', 'OtherTransferCount')]


class ExtendedLimit(ctypes.Structure):
    _fields_ = [('BasicLimitInformation', BasicLimit), ('IoInfo', IoCounters),
                ('ProcessMemoryLimit', ctypes.c_size_t), ('JobMemoryLimit', ctypes.c_size_t),
                ('PeakProcessMemoryUsed', ctypes.c_size_t), ('PeakJobMemoryUsed', ctypes.c_size_t)]


def run_case(exe, env, out_dir, limit, clips, iterations, timeout):
    kernel = ctypes.WinDLL('kernel32', use_last_error=True)
    kernel.CreateJobObjectW.argtypes = [ctypes.c_void_p, wintypes.LPCWSTR]
    kernel.CreateJobObjectW.restype = wintypes.HANDLE
    kernel.SetInformationJobObject.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD]
    kernel.AssignProcessToJobObject.argtypes = [wintypes.HANDLE, wintypes.HANDLE]
    kernel.QueryInformationJobObject.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p,
                                                 wintypes.DWORD, ctypes.c_void_p]
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    job = kernel.CreateJobObjectW(None, None)
    if not job:
        raise ctypes.WinError(ctypes.get_last_error())
    process = None
    stem = out_dir / f'pressure-{limit}mib-{clips}clips'
    try:
        info = ExtendedLimit()
        info.BasicLimitInformation.LimitFlags = 0x200 | 0x2000  # JOB_MEMORY, KILL_ON_JOB_CLOSE
        info.JobMemoryLimit = limit * 1024 * 1024
        if not kernel.SetInformationJobObject(job, 9, ctypes.byref(info), ctypes.sizeof(info)):
            raise ctypes.WinError(ctypes.get_last_error())
        peak_private = peak_rss = samples = 0
        with Path(str(stem) + '.jsonl').open('wb') as out, \
             Path(str(stem) + '-diagnostics.log').open('wb') as err, \
             Path(str(stem) + '-tree.jsonl').open('w', encoding='utf-8') as tree:
            process = subprocess.Popen([str(exe), str(iterations), str(clips)],
                                       env=env, stdout=out, stderr=err)
            if not kernel.AssignProcessToJobObject(job, wintypes.HANDLE(int(process._handle))):
                process.kill()
                process.wait()
                raise ctypes.WinError(ctypes.get_last_error())
            start = time.monotonic()
            timed_out = False
            while process.poll() is None:
                if time.monotonic() - start > timeout:
                    timed_out = True
                    process.kill()
                    break
                sample = sample_tree(process.pid)
                if sample:
                    sample['elapsed_ms'] = (time.monotonic() - start) * 1000
                    tree.write(json.dumps(sample) + '\n')
                    samples += 1
                    peak_private = max(peak_private, sample['private_sum_bytes'])
                    peak_rss = max(peak_rss, sample['rss_sum_bytes'])
                time.sleep(0.02)
            status = process.wait()
        if not kernel.QueryInformationJobObject(job, 9, ctypes.byref(info), ctypes.sizeof(info), None):
            raise ctypes.WinError(ctypes.get_last_error())
        return {'limit_mib':limit, 'clips':clips, 'iterations':iterations, 'exit_code':status,
                'timed_out':timed_out, 'samples':samples, 'job_peak_bytes':info.PeakJobMemoryUsed,
                'sampled_peak_private_bytes':peak_private, 'sampled_peak_rss_bytes':peak_rss}
    finally:
        kernel.CloseHandle(job)
        if process is not None and process.poll() is None:
            process.wait()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--exe', required=True, type=Path)
    parser.add_argument('--runtime', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    parser.add_argument('--limits-mib', nargs='+', type=int, default=[64, 96, 160, 256])
    parser.add_argument('--clips', type=int, default=4)
    parser.add_argument('--iterations', type=int, default=100)
    parser.add_argument('--timeout', type=float, default=120)
    parser.add_argument('--sources', nargs='+', type=Path, help='Independent media files, each at least 60 seconds')
    args = parser.parse_args()
    if os.name != 'nt' or min(args.limits_mib) <= 0 or not 1 <= args.clips <= 16 or args.iterations < 1 or args.timeout <= 0:
        parser.error('requires Windows and positive limits, iterations and timeout; clips must be 1..16')
    args.output.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    env['PATH'] = str(args.runtime.resolve() / 'bin') + os.pathsep + env.get('PATH', '')
    env['OCTAVIUS_LIVE_AUDIO_READER'] = 'gstreamer'
    env['OCTAVIUS_AUDIO_DIAGNOSTICS'] = '1'
    env['OCTAVIUS_GST_AUDIO_DIAGNOSTICS'] = '1'
    if args.sources:
        if any(not p.is_file() for p in args.sources):
            parser.error('all sources must be existing files')
        env['OCTAVIUS_STRESS_SOURCES'] = json.dumps([str(p.resolve()) for p in args.sources])
    results = []
    for limit in args.limits_mib:
        result = run_case(args.exe.resolve(), env, args.output, limit, args.clips, args.iterations, args.timeout)
        results.append(result)
        (args.output / 'pressure-summary.json').write_text(json.dumps(results, indent=2), encoding='utf-8')
        print(json.dumps(result), flush=True)
    return int(any(r['exit_code'] != 0 or r['timed_out'] for r in results))


if __name__ == '__main__':
    raise SystemExit(main())
