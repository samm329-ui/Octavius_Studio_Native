"""Windows resource samples on the same QPC clock as Octavius pipeline traces."""
import ctypes as C
from ctypes import wintypes as W
import json
import os
import threading
import time

import psutil

if os.name == "nt":
    kernel = C.WinDLL("kernel32", use_last_error=True)
    kernel.QueryPerformanceCounter.argtypes = [C.POINTER(C.c_longlong)]
    kernel.QueryPerformanceFrequency.argtypes = [C.POINTER(C.c_longlong)]
    frequency = C.c_longlong()
    kernel.QueryPerformanceFrequency(C.byref(frequency))
    pdh = C.WinDLL("pdh")
    HANDLE = C.c_void_p
    pdh.PdhOpenQueryW.argtypes = [W.LPCWSTR, C.c_size_t, C.POINTER(HANDLE)]
    pdh.PdhAddEnglishCounterW.argtypes = [HANDLE, W.LPCWSTR, C.c_size_t, C.POINTER(HANDLE)]
    pdh.PdhCollectQueryData.argtypes = [HANDLE]
    pdh.PdhCloseQuery.argtypes = [HANDLE]

    class ValueUnion(C.Union):
        _fields_ = [("long", C.c_long), ("double", C.c_double), ("large", C.c_longlong), ("ptr", C.c_void_p)]

    class Formatted(C.Structure):
        _fields_ = [("status", W.DWORD), ("value", ValueUnion)]

    class Item(C.Structure):
        _fields_ = [("name", W.LPWSTR), ("formatted", Formatted)]

    pdh.PdhGetFormattedCounterArrayW.argtypes = [HANDLE, W.DWORD, C.POINTER(W.DWORD),
                                                  C.POINTER(W.DWORD), C.c_void_p]
    pdh.PdhGetFormattedCounterValue.argtypes = [HANDLE, W.DWORD, C.POINTER(W.DWORD), C.POINTER(Formatted)]


def qpc_us():
    value = C.c_longlong()
    if os.name != "nt" or frequency.value <= 0 or not kernel.QueryPerformanceCounter(C.byref(value)):
        return None
    return value.value * 1_000_000 // frequency.value


COUNTERS = {
    "commit_bytes": r"\Memory\Committed Bytes",
    "commit_limit": r"\Memory\Commit Limit",
    "available_bytes": r"\Memory\Available Bytes",
    "page_faults_sec": r"\Memory\Page Faults/sec",
    "pages_input_sec": r"\Memory\Pages Input/sec",
    "disk_read_bytes_sec": r"\PhysicalDisk(_Total)\Disk Read Bytes/sec",
    "disk_read_seconds": r"\PhysicalDisk(_Total)\Avg. Disk sec/Read",
    "disk_queue": r"\PhysicalDisk(_Total)\Current Disk Queue Length",
    "gpu_util": r"\GPU Engine(*)\Utilization Percentage",
    "gpu_running": r"\GPU Engine(*)\Running Time",
    "gpu_dedicated": r"\GPU Process Memory(*)\Dedicated Usage",
    "gpu_shared": r"\GPU Process Memory(*)\Shared Usage",
    "gpu_adapter_dedicated": r"\GPU Adapter Memory(*)\Dedicated Usage",
    "gpu_adapter_shared": r"\GPU Adapter Memory(*)\Shared Usage",
    "thread_pid": r"\Thread(*)\ID Process",
    "thread_id": r"\Thread(*)\ID Thread",
    "thread_switches": r"\Thread(*)\Context Switches/sec",
    "thread_state": r"\Thread(*)\Thread State",
}


class Counters:
    def __init__(self, names=None):
        self.query = C.c_void_p()
        self.handles = {}
        self.errors = {}
        code = pdh.PdhOpenQueryW(None, 0, C.byref(self.query))
        if code:
            raise OSError(f"PdhOpenQuery: {code & 0xffffffff:x}")
        for name, path in COUNTERS.items():
            if names is not None and name not in names:
                continue
            handle = C.c_void_p()
            code = pdh.PdhAddEnglishCounterW(self.query, path, 0, C.byref(handle))
            if code:
                self.errors[name] = f"{code & 0xffffffff:08x}"
            else:
                self.handles[name] = handle
        pdh.PdhCollectQueryData(self.query)

    def collect(self):
        code = pdh.PdhCollectQueryData(self.query)
        if code:
            return {}, {"collect": f"{code & 0xffffffff:08x}"}
        values, errors = {}, {}
        for name, handle in self.handles.items():
            if "(*)" not in COUNTERS[name]:
                value = Formatted()
                code = pdh.PdhGetFormattedCounterValue(handle, 0x200, None, C.byref(value))
                if code or value.status not in (0, 1):
                    errors[name] = f"{(code or value.status) & 0xffffffff:08x}"
                else:
                    values[name] = {"_system": value.value.double}
                continue
            size, count = W.DWORD(), W.DWORD()
            code = pdh.PdhGetFormattedCounterArrayW(handle, 0x200, C.byref(size), C.byref(count), None)
            if not size.value:
                errors[name] = f"{code & 0xffffffff:08x}"
                continue
            buffer = C.create_string_buffer(size.value)
            code = pdh.PdhGetFormattedCounterArrayW(handle, 0x200, C.byref(size), C.byref(count), buffer)
            if code:
                errors[name] = f"{code & 0xffffffff:08x}"
                continue
            items = C.cast(buffer, C.POINTER(Item))
            values[name] = {items[i].name: items[i].formatted.value.double for i in range(count.value)
                            if items[i].name and items[i].formatted.status in (0, 1)}
        return values, errors

    def close(self):
        if self.query:
            pdh.PdhCloseQuery(self.query)
            self.query = None


def process_samples(roots):
    found = {}
    for pid in roots:
        try:
            root = psutil.Process(pid)
            for proc in [root, *root.children(recursive=True)]:
                found[proc.pid] = proc
        except psutil.Error:
            pass
    result = {}
    for pid, proc in found.items():
        try:
            mem, cpu = proc.memory_info(), proc.cpu_times()
            try:
                io = proc.io_counters()
                io_data = {"read_bytes":io.read_bytes,"write_bytes":io.write_bytes,
                           "read_count":io.read_count,"write_count":io.write_count}
            except (psutil.Error, OSError):
                io_data = None
            result[pid] = {"name": proc.name(), "created": proc.create_time(), "io":io_data,
                           "page_faults":getattr(mem,"num_page_faults",None),
                           "cpu_seconds": cpu.user + cpu.system, "rss_bytes": mem.rss,
                           "private_bytes": getattr(mem, "private", None),
                           "threads": {t.id: t.user_time + t.system_time for t in proc.threads()}}
        except (psutil.Error, OSError):
            pass
    return result


class ResourceTrace:
    def __init__(self, output, roots, interval=1.0):
        self.output, self.roots, self.interval = output, roots, interval
        self.stop = threading.Event()
        self.thread = threading.Thread(target=self.run, daemon=True)
        self.error = None
        self.cpu_seconds = self.wall_seconds = 0
        self.samples = self.max_sample_us = 0

    def start(self):
        self.thread.start()

    def close(self):
        self.stop.set()
        self.thread.join(timeout=15)

    def run(self):
        counters = thread_counters = None
        wall_start, cpu_start = time.monotonic(), time.thread_time()
        try:
            thread_names = {k for k in COUNTERS if k.startswith("thread_")}
            counters = Counters(set(COUNTERS)-thread_names)
            thread_counters = Counters(thread_names)
            last_thread_sample = 0
            with open(self.output, "w", encoding="utf-8", buffering=1) as out:
                out.write(json.dumps({"event": "counter_status", "qpc_us": qpc_us(),
                                      "unavailable": counters.errors}) + "\n")
                while not self.stop.wait(self.interval):
                    start = qpc_us()
                    processes = process_samples(self.roots())
                    values, errors = counters.collect()
                    pids = set(processes)
                    threads = []
                    thread_span = None
                    if start-last_thread_sample >= 2_000_000:
                        thread_start = qpc_us()
                        tv, te = thread_counters.collect()
                        thread_span = [thread_start, qpc_us()]
                        last_thread_sample = thread_start
                        errors.update(te)
                        thread_pid, thread_id = tv.get("thread_pid", {}), tv.get("thread_id", {})
                        switches, states = tv.get("thread_switches", {}), tv.get("thread_state", {})
                        threads = [{"pid": int(pid), "tid": int(thread_id[key]),
                                    "switches_sec": switches.get(key), "state": states.get(key)}
                                   for key, pid in thread_pid.items()
                                   if int(pid) in pids and key in thread_id]
                    import re
                    gpu = values.get("gpu_util", {})
                    engines = {}
                    for key, val in gpu.items():
                        engine = re.sub(r"pid_\d+_", "", key.lower())
                        engines[engine] = engines.get(engine, 0) + val
                    values["gpu_engine_system_util"] = engines
                    for name in ("gpu_util", "gpu_running", "gpu_dedicated", "gpu_shared"):
                        values[name] = {k:v for k,v in values.get(name, {}).items()
                                        if any(f"pid_{pid}_" in k.lower() for pid in pids)}
                    self.samples += 1
                    self.max_sample_us = max(self.max_sample_us, qpc_us()-start)
                    out.write(json.dumps({"event": "sample", "qpc_us": start, "end_qpc_us": qpc_us(),
                                          "processes": processes, "threads": threads, "thread_sample_qpc_span":thread_span,
                                          "counters": values, "errors": errors}) + "\n")
        except Exception as error:
            self.error = repr(error)
        finally:
            self.cpu_seconds = time.thread_time()-cpu_start
            self.wall_seconds = time.monotonic()-wall_start
            if counters:
                counters.close()
            if thread_counters:
                thread_counters.close()


if __name__ == "__main__":
    import argparse
    p = argparse.ArgumentParser()
    p.add_argument("--pid", type=int, required=True)
    p.add_argument("--output", required=True)
    p.add_argument("--seconds", type=float, default=5)
    args = p.parse_args()
    trace = ResourceTrace(args.output, lambda: [args.pid])
    trace.start()
    time.sleep(args.seconds)
    trace.close()
    if trace.error:
        raise RuntimeError(trace.error)
