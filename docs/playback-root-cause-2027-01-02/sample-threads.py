"""Sample CPU time per thread in the owned desktop process tree (Windows)."""
import ctypes
import json
import sys
import time

import psutil

kernel = ctypes.WinDLL('kernel32', use_last_error=True)
kernel.OpenThread.argtypes = [ctypes.c_ulong, ctypes.c_int, ctypes.c_ulong]
kernel.OpenThread.restype = ctypes.c_void_p
kernel.GetThreadDescription.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_void_p)]
kernel.GetThreadDescription.restype = ctypes.c_long
kernel.LocalFree.argtypes = [ctypes.c_void_p]
kernel.CloseHandle.argtypes = [ctypes.c_void_p]
names = {}


def description(tid):
    if tid in names:
        return names[tid]
    handle = kernel.OpenThread(0x0800, False, tid)  # query limited information
    name = ''
    if handle:
        ptr = ctypes.c_void_p()
        try:
            if kernel.GetThreadDescription(handle, ctypes.byref(ptr)) == 0 and ptr.value:
                name = ctypes.wstring_at(ptr.value)
                kernel.LocalFree(ptr)
        finally:
            kernel.CloseHandle(handle)
    names[tid] = name
    return name


root = psutil.Process(int(sys.argv[1]))
with open(sys.argv[2], 'w', encoding='utf8') as out:
    while root.is_running():
        try:
            processes = [root, *root.children(recursive=True)]
        except psutil.Error:
            break
        for proc in processes:
            try:
                for thread in proc.threads():
                    out.write(json.dumps(dict(unix_ms=time.time_ns() / 1e6, pid=proc.pid,
                        process=proc.name(), tid=thread.id, name=description(thread.id),
                        cpu_seconds=thread.user_time + thread.system_time)) + '\n')
            except (psutil.Error, OSError):
                pass
        out.flush()
        time.sleep(1)
