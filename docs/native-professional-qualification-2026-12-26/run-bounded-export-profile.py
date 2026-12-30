"""Run the repository export_profile executable with host-pressure guards.

Windows and psutil are required. Outputs go to a new directory supplied by the
operator. Only processes started by this script are eligible for termination.
"""
import argparse
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import subprocess
import time

import psutil


class PerformanceInformation(ctypes.Structure):
    _fields_ = [("cb", wintypes.DWORD)] + [
        (name, ctypes.c_size_t) for name in (
            "CommitTotal", "CommitLimit", "CommitPeak", "PhysicalTotal",
            "PhysicalAvailable", "SystemCache", "KernelTotal", "KernelPaged",
            "KernelNonpaged", "PageSize",
        )
    ] + [(name, wintypes.DWORD) for name in (
        "HandleCount", "ProcessCount", "ThreadCount",
    )]


def commit_headroom():
    info = PerformanceInformation()
    info.cb = ctypes.sizeof(info)
    if not ctypes.windll.psapi.GetPerformanceInfo(ctypes.byref(info), info.cb):
        raise ctypes.WinError()
    return (info.CommitLimit - info.CommitTotal) * info.PageSize


def stop_owned(process):
    try:
        children = process.children(recursive=True)
    except psutil.NoSuchProcess:
        children = []
    for child in reversed(children):
        try:
            child.terminate()
        except psutil.NoSuchProcess:
            pass
    try:
        process.terminate()
    except psutil.NoSuchProcess:
        pass
    _, alive = psutil.wait_procs(children + [process], timeout=3)
    for item in alive:
        try:
            item.kill()
        except psutil.NoSuchProcess:
            pass


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("executable", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--frames", type=int, default=5)
    parser.add_argument("--size", choices=("1920x1080", "3840x2160"), action="append")
    parser.add_argument("--decode-edge", type=int)
    parser.add_argument("--timeout", type=int, default=180)
    parser.add_argument("--min-commit-mib", type=int, default=512)
    parser.add_argument("--min-physical-mib", type=int, default=256)
    parser.add_argument("--max-tree-mib", type=int, default=2048)
    args = parser.parse_args()
    assert args.executable.is_file() and args.frames > 0
    args.output.mkdir(exist_ok=False, parents=True)
    mib = 1024 * 1024
    results = []
    sizes = [tuple(map(int, size.split("x"))) for size in
             (args.size or ["1920x1080", "3840x2160"])]
    for width, height in sizes:
        if (commit_headroom() < args.min_commit_mib * mib
                or psutil.virtual_memory().available < args.min_physical_mib * mib):
            results.append({"size": [width, height], "status": "skipped_host_pressure"})
            continue
        folder = args.output / f"{width}x{height}"
        env = os.environ.copy()
        env.update({
            "OCTAVIUS_PROFILE_W": str(width), "OCTAVIUS_PROFILE_H": str(height),
            "OCTAVIUS_PROFILE_FPS": "30", "OCTAVIUS_PROFILE_FRAMES": str(args.frames),
            "OCTAVIUS_PROFILE_RUNS": "1", "OCTAVIUS_PROFILE_OUT": str(folder),
            "OCTAVIUS_EXPORT_PROFILE": "1",
        })
        env.pop("OCTAVIUS_PROFILE_MULTILAYER", None)
        env.pop("OCTAVIUS_PREVIEW_MAX_EDGE", None)
        if args.decode_edge is not None:
            env["OCTAVIUS_PREVIEW_MAX_EDGE"] = str(args.decode_edge)
        start = time.monotonic()
        peak = 0
        minimum_commit = commit_headroom()
        minimum_physical = psutil.virtual_memory().available
        reason = None
        with (args.output / f"{width}x{height}.log").open("wb") as log:
            child = subprocess.Popen([str(args.executable.resolve())], env=env,
                                     stdout=log, stderr=subprocess.STDOUT)
            process = psutil.Process(child.pid)
            while child.poll() is None:
                try:
                    tree = [process] + process.children(recursive=True)
                    rss = 0
                    for item in tree:
                        try:
                            rss += item.memory_info().rss
                        except psutil.NoSuchProcess:
                            pass
                    peak = max(peak, rss)
                    minimum_commit = min(minimum_commit, commit_headroom())
                    minimum_physical = min(minimum_physical, psutil.virtual_memory().available)
                    if minimum_commit < args.min_commit_mib * mib:
                        reason = "commit_pressure"
                    elif minimum_physical < args.min_physical_mib * mib:
                        reason = "physical_pressure"
                    elif rss > args.max_tree_mib * mib:
                        reason = "tree_memory_limit"
                    elif time.monotonic() - start > args.timeout:
                        reason = "timeout"
                    if reason:
                        stop_owned(process)
                        break
                except psutil.NoSuchProcess:
                    break
                time.sleep(0.1)
            child.wait(timeout=10)
        log_text = (args.output / f"{width}x{height}.log").read_text(encoding="utf-8", errors="replace")
        output_exists = (folder / "out-0.mp4").is_file()
        profile_succeeded = (
            "RUN 0:" in log_text and "RUN 0: FAILED" not in log_text and output_exists
        )
        results.append({
            "size": [width, height], "frames": args.frames, "fps": 30,
            "decode_edge_override": args.decode_edge,
            "status": reason or ("completed" if child.returncode == 0 and profile_succeeded else "failed"),
            "output_exists": output_exists,
            "exit_code": child.returncode, "wall_seconds": time.monotonic() - start,
            "sampled_tree_peak_mib": peak / mib,
            "minimum_commit_headroom_mib": minimum_commit / mib,
            "minimum_physical_available_mib": minimum_physical / mib,
        })
    (args.output / "summary.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
