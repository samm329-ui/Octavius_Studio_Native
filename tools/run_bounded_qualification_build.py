"""Run an owned Windows qualification build while watching system commit.

Only the process tree created by this script is stopped. This is a guardrail,
not a guarantee against a sudden allocation spike. Requires psutil.
"""
import argparse
import ctypes
from ctypes import wintypes
import os
from pathlib import Path
import subprocess
import time

import psutil


class MemoryStatus(ctypes.Structure):
    _fields_ = [('length', wintypes.DWORD), ('load', wintypes.DWORD)] + [
        (name, ctypes.c_uint64) for name in ('total_phys', 'avail_phys', 'total_page',
        'avail_page', 'total_virtual', 'avail_virtual', 'avail_extended')]


def available_commit():
    status = MemoryStatus()
    status.length = ctypes.sizeof(status)
    if not ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(status)):
        raise ctypes.WinError()
    return status.avail_page


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--log', type=Path, required=True)
    p.add_argument('--minimum-mib', type=int, default=700)
    p.add_argument('--timeout', type=float, default=600)
    p.add_argument('command', nargs=argparse.REMAINDER)
    a = p.parse_args()
    command = a.command[1:] if a.command[:1] == ['--'] else a.command
    if os.name != 'nt' or not command or a.minimum_mib < 1:
        p.error('requires Windows, a command and a positive commit threshold')
    if available_commit() < a.minimum_mib * 1024**2:
        print('Build skipped because available system commit is below threshold')
        return 2
    a.log.parent.mkdir(parents=True, exist_ok=True)
    with a.log.open('wb') as log:
        proc = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT,
                                creationflags=subprocess.CREATE_NO_WINDOW)
        start = time.monotonic()
        reason = None
        while proc.poll() is None:
            if available_commit() < a.minimum_mib * 1024**2:
                reason = 'available system commit below threshold'
            elif time.monotonic() - start > a.timeout:
                reason = 'build timeout'
            if reason:
                try:
                    children = psutil.Process(proc.pid).children(recursive=True)
                except psutil.Error:
                    children = []
                for child in reversed(children):
                    try: child.kill()
                    except psutil.Error: pass
                proc.kill()
                break
            time.sleep(0.5)
        code = proc.wait()
    print(f'exit={code}; stop_reason={reason or "none"}; log={a.log}')
    return 2 if reason else code


if __name__ == '__main__':
    raise SystemExit(main())
