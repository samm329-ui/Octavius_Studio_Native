"""Bounded V2.1 evidence runner. Requires psutil and runs from the repository root."""

import argparse
import datetime as dt
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import time

import psutil


ROOT = Path(__file__).resolve().parents[3]
EVIDENCE = Path(__file__).resolve().parent
SOURCE_SUFFIXES = {".rs", ".ts", ".tsx", ".js", ".mjs", ".py", ".toml", ".lock", ".json"}


def timestamp() -> str:
    return dt.datetime.now(dt.timezone.utc).isoformat()


def git(*args: str) -> bytes:
    return subprocess.check_output(["git", "--no-optional-locks", *args], cwd=ROOT)


def fingerprint() -> str:
    digest = hashlib.sha256(git("rev-parse", "HEAD") + git("diff", "--cached", "--binary", "--no-ext-diff"))
    paths = git("ls-files", "-m", "-o", "--exclude-standard", "-z").decode("utf-8", "surrogateescape").split("\0")
    for name in sorted(set(paths)):
        path = ROOT / name
        if not name or path.suffix.lower() not in SOURCE_SUFFIXES or name.startswith("docs/"):
            continue
        digest.update(name.encode("utf-8", "surrogateescape") + b"\0")
        if not path.is_file():
            digest.update(b"missing")
            continue
        with path.open("rb") as source:
            for chunk in iter(lambda: source.read(1024 * 1024), b""):
                digest.update(chunk)
    return digest.hexdigest()


def sample_tree(pid: int) -> dict:
    try:
        root = psutil.Process(pid)
        processes = [root, *root.children(recursive=True)]
    except psutil.Error:
        processes = []
    rows = []
    for process in processes:
        try:
            mem = process.memory_info()
            cpu = process.cpu_times()
            rows.append({"pid": process.pid, "name": process.name(), "rss": mem.rss,
                         "private": getattr(mem, "private", None), "cpu_seconds": cpu.user + cpu.system})
        except psutil.Error:
            pass
    return {"time": timestamp(), "available_memory": psutil.virtual_memory().available, "processes": rows}


def stop_tree(process: subprocess.Popen) -> None:
    try:
        children = psutil.Process(process.pid).children(recursive=True)
    except psutil.Error:
        children = []
    for child in reversed(children):
        try:
            child.terminate()
        except psutil.Error:
            pass
    process.terminate()
    try:
        process.wait(timeout=10)
    except subprocess.TimeoutExpired:
        process.kill()
    _, alive = psutil.wait_procs(children, timeout=5)
    for child in alive:
        try:
            child.kill()
        except psutil.Error:
            pass
    process.wait()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--name", required=True)
    parser.add_argument("--cwd", required=True)
    parser.add_argument("--timeout", type=float, default=900)
    parser.add_argument("--min-available-gib", type=float, default=0.5)
    parser.add_argument("--min-disk-gib", type=float, default=2)
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    command = args.command[1:] if args.command[:1] == ["--"] else args.command
    if not command or not args.name.replace("-", "").isalnum():
        parser.error("a safe evidence name and command are required")
    stem = EVIDENCE / args.name
    log, samples, record = (Path(str(stem) + suffix) for suffix in (".log", ".resources.jsonl", ".json"))
    if any(path.exists() for path in (log, samples, record)):
        parser.error("evidence already exists; choose a new name")
    executable = shutil.which(command[0]) or command[0]
    actual = [executable, *command[1:]]
    if os.name == "nt" and executable.lower().endswith((".cmd", ".bat")):
        actual = [os.environ.get("COMSPEC", "cmd.exe"), "/d", "/s", "/c", subprocess.list2cmdline(actual)]
    data = {"command": command, "actual_command": actual, "cwd": str(Path(args.cwd).resolve()),
            "timeout_seconds": args.timeout, "source_before": fingerprint(), "start": timestamp(),
            "min_available_gib": args.min_available_gib, "min_disk_gib": args.min_disk_gib,
            "environment": {key: os.environ.get(key) for key in
                            ("CARGO_TARGET_DIR", "CARGO_BUILD_JOBS", "TAURI_CONFIG", "OCTAVIUS_STORE_PROBE")}}
    start = time.monotonic()
    outcome = "launch_error"
    with log.open("xb") as output, samples.open("x", encoding="utf8") as telemetry:
        try:
            process = subprocess.Popen(actual, cwd=args.cwd, stdout=output, stderr=subprocess.STDOUT)
            data["pid"] = process.pid
            low_memory_samples = 0
            while process.poll() is None:
                sample = sample_tree(process.pid)
                sample["disk_free"] = shutil.disk_usage(args.cwd).free
                telemetry.write(json.dumps(sample) + "\n")
                telemetry.flush()
                low_memory_samples = low_memory_samples + 1 if sample["available_memory"] < args.min_available_gib * 2**30 else 0
                if low_memory_samples >= 3 or sample["disk_free"] < args.min_disk_gib * 2**30:
                    outcome = "resource_guard"
                    stop_tree(process)
                    break
                if time.monotonic() - start > args.timeout:
                    outcome = "timeout"
                    stop_tree(process)
                    break
                time.sleep(1)
            else:
                outcome = "pass" if process.returncode == 0 else "fail"
            data["exit_code"] = process.wait()
        except OSError as error:
            data["error"] = str(error)
    data.update(end=timestamp(), elapsed_seconds=round(time.monotonic() - start, 3), outcome=outcome,
                source_after=fingerprint())
    data["source_unchanged"] = data["source_before"] == data["source_after"]
    record.write_text(json.dumps(data, indent=2), encoding="utf8")
    print(json.dumps(data, indent=2))
    return 0 if outcome == "pass" and data["source_unchanged"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
